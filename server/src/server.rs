use mio::net::TcpListener;
use mio::{Events, Interest, Poll, Token};
use serde_json::Value;
use std::io::{self, Read, Write};

use std::net::SocketAddr;

use log::{debug, error, info};

use crate::services::account_manager::AccountManager;
use crate::services::clients::{Client, Clients};
use crate::services::game_services::pieces;
use crate::services::lobbies::Lobbies;
use crate::services::players::{Player, Players};
use crate::services::protocol::Request;

const SERVER: Token = Token(0);

pub struct Server {
    address: String,
    port: String,
    lobbies: Lobbies,
    clients: Clients,
    poll: Poll,
    players: Players,
    account_manager: AccountManager,
}

impl Server {
    pub fn new(port: u16) -> Server {
        Server {
            address: String::from("0.0.0.0"),
            port: port.to_string(),
            lobbies: Lobbies::new(),
            clients: Clients::new(),
            poll: Poll::new().unwrap(),
            players: Players::new(),
            account_manager: AccountManager::new(),
        }
    }

    // MAIN LOOP

    pub fn start_server(&mut self) -> io::Result<()> {
        let mut events = Events::with_capacity(1024);

        let address: SocketAddr = format!("{}:{}", self.address, self.port).parse().unwrap();

        let mut listener = TcpListener::bind(address)?;

        self.poll
            .registry()
            .register(&mut listener, SERVER, Interest::READABLE)?;

        let mut next_token = 1;

        info!("Serveur démarré sur {}:{}", self.address, self.port);

        loop {
            match self.poll.poll(&mut events, None) {
                Ok(()) => {}
                Err(_e) => {
                    error!("poll error: {}", _e);
                }
            };

            for event in events.iter() {
                let token = event.token();
                let readable = event.is_readable();
                let writable = event.is_writable();

                // Nouvelle connexion
                if token == SERVER {
                    match self.accept_connections(&mut listener, &mut next_token) {
                        Ok(()) => {}
                        Err(_e) => {
                            error!("Accept connection level, {}", _e);
                        }
                    };
                    continue;
                }

                // Événement client
                match self.handle_client_event(token, readable, writable) {
                    Ok(()) => {}
                    Err(_e) => {
                        error!("Client event level, {}", _e);
                    }
                };
            }
        }
    }

    // CONNECTION MANAGEMENT

    fn accept_connections(
        &mut self,
        listener: &mut TcpListener,
        next_token: &mut usize,
    ) -> io::Result<()> {
        loop {
            match listener.accept() {
                Ok((mut socket, addr)) => {
                    let token = Token(*next_token);
                    *next_token += 1;

                    info!("Connexion : {}", addr);

                    self.poll
                        .registry()
                        .register(&mut socket, token, Interest::READABLE)?;

                    self.clients.insert(token, Client::new(socket, token));
                }

                Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => {
                    break;
                }

                Err(ref e) if e.kind() == io::ErrorKind::Interrupted => {
                    continue;
                }

                Err(e) => return Err(e),
            }
        }

        Ok(())
    }

    fn disconnect_client(&mut self, token: Token) -> io::Result<()> {
        if let Some(mut client) = self.clients.list.remove(&token) {
            let messages = self.lobbies.player_disconnection(&token, &self.clients);
            for (lobby_id, message) in messages {
                self.broadcast_to_lobby(lobby_id, &message)?;
            }
            let _ = self.poll.registry().deregister(&mut client.socket);
            info!("Client {:?} déconnecté", token);
        }
        Ok(())
    }

    // CLIENT EVENT MANAGEMENT

    fn handle_client_event(
        &mut self,
        token: Token,
        readable: bool,
        writable: bool,
    ) -> io::Result<()> {
        // Réception des messages
        let mut disconnected = false;

        if readable {
            let (messages, disconnected_read) = self.read_messages(token);
            disconnected = disconnected_read;

            // Traitement des messages reçus
            if !disconnected {
                for message in messages {
                    info!("Client {:?} : {}", token, message);

                    self.handle_message(token, &message)?;
                }
            }
        }

        if disconnected {
            self.disconnect_client(token);
            return Ok(());
        }

        // Envoi des messages en attente
        if writable {
            disconnected = self.flush_client(token);
        }

        if disconnected {
            self.disconnect_client(token);
            return Ok(());
        }

        // Mise à jour des événements Mio
        self.update_client_interest(token)?;

        Ok(())
    }

    // READING messages

    fn read_messages(&mut self, token: Token) -> (Vec<String>, bool) {
        let mut messages = Vec::new();
        let mut disconnected = false;

        // for e in self.clients.list.keys() {
        //     self.clients.list.get(&e).unwrap();
        // }
        if let Some(client) = self.clients.list.get_mut(&token) {
            let mut temp = [0u8; 4096];

            loop {
                match client.socket.read(&mut temp) {
                    Ok(0) => {
                        disconnected = true;
                        break;
                    }

                    Ok(size) => {
                        client.buffer.extend_from_slice(&temp[..size]);

                        while let Some(pos) = client.buffer.iter().position(|&b| b == b'$') {
                            let line: Vec<u8> = client.buffer.drain(..=pos).collect();

                            let message = String::from_utf8_lossy(&line[..line.len() - 1])
                                .trim_end_matches('\r')
                                .to_string();

                            debug!("message = {}", &message);
                            messages.push(message);
                        }
                    }

                    Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => {
                        break;
                    }

                    Err(ref e) if e.kind() == io::ErrorKind::Interrupted => {
                        continue;
                    }

                    Err(_) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }

        (messages, disconnected)
    }

    // =========================================================
    // WRITING
    // =========================================================

    fn flush_client(&mut self, token: Token) -> bool {
        let Some(client) = self.clients.list.get_mut(&token) else {
            return false;
        };

        loop {
            if client.sent == client.outgoing.len() {
                client.outgoing.clear();
                client.sent = 0;

                break;
            }

            match client.socket.write(&client.outgoing[client.sent..]) {
                Ok(0) => {
                    return true;
                }

                Ok(size) => {
                    client.sent += size;
                }

                Err(ref e) if e.kind() == io::ErrorKind::WouldBlock => {
                    break;
                }

                Err(ref e) if e.kind() == io::ErrorKind::Interrupted => {
                    continue;
                }

                Err(_) => {
                    return true;
                }
            }
        }

        false
    }

    fn update_client_interest(&mut self, token: Token) -> io::Result<()> {
        // Mise à jour des événements Mio
        if let Some(client) = self.clients.list.get_mut(&token) {
            let interest = if client.sent < client.outgoing.len() {
                Interest::READABLE.add(Interest::WRITABLE)
            } else {
                Interest::READABLE
            };

            self.poll
                .registry()
                .reregister(&mut client.socket, token, interest)?;
        }

        Ok(())
    }

    // MESSAGE SENDING

    // Envoi à un seul client
    pub fn send_to_client(&mut self, token: Token, message: &str) -> io::Result<()> {
        if let Some(client) = self.clients.list.get_mut(&token) {
            debug!("send to {}: {}", token.0, message);
            client.outgoing.extend_from_slice(message.as_bytes());

            self.update_client_interest(token)?;
        }

        Ok(())
    }

    // Envoi à une liste de clients
    pub fn send_to_clients(&mut self, tokens: &[Token], message: &str) -> io::Result<()> {
        for &token in tokens {
            self.send_to_client(token, message)?;
        }

        Ok(())
    }

    // Broadcast à un lobby
    pub fn broadcast_to_lobby(&mut self, lobby: usize, message: &str) -> io::Result<()> {
        let tokens = self
            .lobbies
            .list
            .get(&lobby)
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Lobby introuvable"))?
            .list_players
            .clone();

        self.send_to_clients(&tokens, message)?;

        Ok(())
    }

    fn handle_message(&mut self, sender: Token, message: &str) -> io::Result<()> {
        // Décodage JSON
        let parsed: Value = match serde_json::from_str(message) {
            Ok(value) => value,
            Err(e) => {
                error!("JSON invalide : {}", e);

                return self.send_to_client(
                    sender,
                    &Self::make_response(
                        "error",
                        "error",
                        serde_json::json!({"message": "Invalid JSON"}),
                    ),
                );
            }
        };

        //######################
        let request_value = parsed.get("request").unwrap_or(&parsed);

        let request: Request = match serde_json::from_value(request_value.clone()) {
            Ok(request) => request,
            Err(e) => {
                error!("Requête invalide : {}", e);

                return self.send_to_client(
                    sender,
                    &Self::make_response(
                        "error",
                        "error",
                        serde_json::json!({"message": "Invalid request"}),
                    ),
                );
            }
        };

        debug!(
            "Requête reçue : type={}, header={}",
            request.request_type, request.header
        );

        if self.clients.get_connection_value(&sender) {
            match (request.request_type.as_str(), request.header.as_str()) {
                ("server", _header) => match _header {
                    "get_points" => match self.clients.get_username(&sender) {
                        None => {}
                        Some(_u) => {
                            let points = match self.account_manager.get_user_points(&_u) {
                                Ok(_p) => _p as i32,
                                Err(_e) => {
                                    error!("Polars: {}", _e);
                                    0 as i32
                                }
                            };
                            let response = serde_json::json!({
                                "type": "server",
                                "header": "points",
                                "data": &serde_json::json!({
                                    "points": points,
                                })
                            })
                            .to_string()
                                + "$";
                            self.send_to_client(sender, &response)?;
                        }
                    },
                    _ => {}
                },
                ("lobbies", _) => {
                    let (lobby, response) = self.lobbies.handle_request(
                        sender,
                        request.header.as_str(),
                        &request.data,
                        &self.clients,
                    );
                    if response != String::from("") {
                        if lobby != "".to_string() {
                            match self.lobbies.get_lobby_id_by_name(&lobby) {
                                Some(_id) => {
                                    self.broadcast_to_lobby(_id, &response)?;
                                }
                                None => {}
                            };
                        } else {
                            self.send_to_client(sender, &response)?;
                        }
                    }
                }
                ("game", "start_game") => {
                    self.handle_start_game(sender, &request.data)?;
                }

                ("game", _) => {
                    let lobby_name = match request.data["lobby_name"].as_str() {
                        Some(_s) => _s.to_string(),
                        None => "".to_string(),
                    };
                    //pas fou comme logique, faudrait pouvoir get un lobby par son nom, plutôt que forcément passer par son id
                    match self.lobbies.get_lobby_id_by_name(&lobby_name) {
                        Some(id) => {
                            match self.lobbies.list.get_mut(&id) {
                                Some(l) => {
                                    let (receiver, response) = l.handle_request(
                                        sender,
                                        "game",
                                        request.header.as_str(),
                                        &request.data,
                                        &self.account_manager,
                                        &self.clients,
                                    );
                                    if response != "".to_string() {
                                        if receiver == Token(0) {
                                            self.broadcast_to_lobby(id, response.as_str())?;
                                        } else {
                                            self.send_to_client(receiver, response.as_str())?;
                                        }
                                    }
                                }
                                None => {
                                    return Err(io::Error::new(
                                        io::ErrorKind::NotFound,
                                        "Lobby introuvable",
                                    ));
                                }
                            };
                        }
                        None => {
                            return Err(io::Error::new(
                                io::ErrorKind::NotFound,
                                "Lobby introuvable",
                            ));
                        }
                    }
                }
                ("chat", _) => {
                    let lobby_name = match request.data["lobby_name"].as_str() {
                        Some(_name) => _name.to_string(),
                        None => "".to_string(),
                    };
                    match self.lobbies.get_lobby_id_by_name(&lobby_name) {
                        Some(id) => {
                            match self.lobbies.list.get_mut(&id) {
                                Some(l) => {
                                    let (r, response) = l.handle_request(
                                        sender,
                                        "chat",
                                        request.header.as_str(),
                                        &request.data,
                                        &self.account_manager,
                                        &self.clients,
                                    );
                                    if response != "".to_string() {
                                        self.broadcast_to_lobby(id, response.as_str())?;
                                    }
                                }
                                None => {
                                    return Err(io::Error::new(
                                        io::ErrorKind::NotFound,
                                        "Lobby introuvable",
                                    ));
                                }
                            };
                        }
                        None => {
                            return Err(io::Error::new(
                                io::ErrorKind::NotFound,
                                "Lobby introuvable",
                            ));
                        }
                    }
                }
                ("send_pieces", _) => {
                    debug!("send_pieces request received from client {:?}", sender);
                    let pieces_json = pieces::Pieces::read_pieces_from_json_file();
                    self.send_to_client(
                        sender,
                        &Self::make_response(
                            "send_pieces",
                            "pieces",
                            serde_json::json!({"pieces": pieces_json}),
                        ),
                    )?;
                }
                _ => {
                    error!(
                        "Requête inconnue : {} / {}",
                        request.request_type, request.header
                    );
                }
            }
        } else {
            match (request.request_type.as_str(), request.header.as_str()) {
                ("username", "connect") => {
                    self.handle_new_connection(sender, &request.data)?;
                }
                ("username", "new_account") => {
                    self.handle_new_account(sender, &request.data)?;
                }
                _ => {
                    error!(
                        "Requête inconnue : {} / {}",
                        request.request_type, request.header
                    );
                }
            }
        }

        Ok(())
    }

    // pour construire les réponses JSON
    fn make_response(response_type: &str, response_header: &str, data: Value) -> String {
        serde_json::json!({
            "type": response_type,
            "header": response_header,
            "data": data
        })
        .to_string()
            + "$"
    }

    // USERNAME

    fn handle_new_connection(&mut self, sender: Token, data: &Value) -> io::Result<()> {
        let username = data.get("username").and_then(Value::as_str).unwrap_or("");
        let password = data.get("password").and_then(Value::as_str).unwrap_or("");

        info!("Tentative de connection au compte {}", username);

        match self
            .account_manager
            .login(username.to_string(), password.to_string())
        {
            Ok(_) => {
                let accepted = self
                    .players
                    .add_player(sender, Player::new(String::from(username)));

                self.clients
                    .set_client_connection_state(&sender, true, username.to_string())?;

                return self.send_to_client(
                    sender,
                    &Self::make_response(
                        "username",
                        "connection",
                        serde_json::json!({
                            "accept": accepted,
                        }),
                    ),
                );
            }
            Err(_e) => {
                error!("Polars: {}", _e);
                return self.send_to_client(
                    sender,
                    &Self::make_response(
                        "username",
                        "connection",
                        serde_json::json!({
                            "accept": "false"
                        }),
                    ),
                );
            }
        }
    }

    fn handle_new_account(&mut self, sender: Token, data: &Value) -> io::Result<()> {
        let username = data.get("username").and_then(Value::as_str).unwrap_or("");
        let password = data.get("password").and_then(Value::as_str).unwrap_or("");

        info!("Tentative de création du compte {}", username);

        match self
            .account_manager
            .create_account(username.to_string(), password.to_string())
        {
            Ok(_) => {
                let accepted = self
                    .players
                    .add_player(sender, Player::new(String::from(username)));

                self.clients
                    .set_client_connection_state(&sender, true, username.to_string())?;

                return self.send_to_client(
                    sender,
                    &Self::make_response(
                        "username",
                        "connection",
                        serde_json::json!({
                            "accept": accepted
                        }),
                    ),
                );
            }
            Err(_e) => {
                error!("Polars: {}", _e);
                return self.send_to_client(
                    sender,
                    &Self::make_response(
                        "username",
                        "connection",
                        serde_json::json!({
                            "accept": "false"
                        }),
                    ),
                );
            }
        }
    }

    // GAME

    fn handle_start_game(&mut self, sender: Token, data: &Value) -> io::Result<()> {
        // let player = self.players.get_player(sender).unwrap();
        // let lobby: usize = player.lobby.unwrap();
        let n = data["players"].as_i64().unwrap_or(0);
        let mut id = -1;
        if n > 1 && n < 5 {
            id = self.lobbies.get_player_lobby_id(sender);
        }

        let mut n = n;
        if id != -1 {
            let present = self.lobbies.get_clients_from_lobby(id as usize).len() as i64;
            n = n.min(present);
            if n < 2 {
                id = -1;
            }
        }

        if id != -1 {
            let id = id as usize;
            let n = n as i8;

            let (x, y, p) = self.lobbies.start_game_by_lobby_id(id, n, 9);
            let players = self.lobbies.get_clients_from_lobby(id);

            //récupérer pseudos tous les joueurs et tous les spectateurs
            let mut players_usernames: Vec<String> = Vec::new();
            let mut spectators: Vec<String> = Vec::new();
            for i in 0..players.len() {
                let username = match self.clients.get_username(&players[i]) {
                    Some(_u) => _u,
                    None => "disconnected".to_string(),
                };
                if username != "".to_string() {
                    if i < n as usize {
                        players_usernames.push(username.clone());
                    } else {
                        spectators.push(username.clone());
                    }
                }
            }

            for i in 0..players.len() {
                self.send_to_client(
                    players[i as usize],
                    &Self::make_response(
                        "game",
                        "game_is_starting",
                        serde_json::json!({
                            "accept": true,
                            "color": i,
                            "number_player": n,
                            "board_size": 9,
                            "x": x,
                            "y": y,
                            "pieces": p,
                            "players": players_usernames,
                            "spectators": spectators
                        }),
                    ),
                )?;
            }

            Ok(())
        } else {
            self.send_to_client(
                sender,
                &Self::make_response(
                    "game",
                    "game_is_starting",
                    serde_json::json!({
                        "accept": false
                    }),
                ),
            )
        }
    }

    fn handle_is_the_game_starting(&mut self, sender: Token) -> io::Result<()> {
        // vérifier l'état de la partie

        self.send_to_client(
            sender,
            &Self::make_response(
                "game",
                "game_is_starting",
                serde_json::json!({
                    "accept": false,
                    "color": ""
                }),
            ),
        )
    }

    fn handle_quitted_game(&mut self, sender: Token) -> io::Result<()> {
        // gerer le départ du joueur

        self.send_to_client(
            sender,
            &Self::make_response("game", "game_quitted", serde_json::json!({})),
        )
    }
}
