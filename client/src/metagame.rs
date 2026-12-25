use std::str::FromStr;

use console_engine::ConsoleEngine;
use serde_json::Value;

use crate::chat::Chat;
use crate::client::Client;
use crate::game::Game;
use crate::menus::config::Config;
use crate::menus::home::Home;
use crate::menus::popup::Popup;
use crate::menus::replay::Replay;
use crate::types::protocol::Response;
use crate::types::states::{Focus, State};

use crate::menus::in_lobby::InLobby;
use crate::menus::select_lobby::SelectLobby;
use crate::menus::text_input::TextInput;

pub struct Metagame {
    client: Client,
    engine: ConsoleEngine,
    state: State,
    focus: Focus,
    game: Game,
    chat: Chat,

    home: SelectLobby,
    home_layout: Home,
    enter_username: TextInput,
    lobby_selector: SelectLobby,
    lobby_creator: TextInput,
    in_lobby: InLobby,
    config: Config,
    saves_selector: SelectLobby,
    replay: Replay,
    popup_quit_game: Popup,

    username: String,
    password: String,
    points: usize,
}

const SAVES_DIR: &str = "saves";

impl Metagame {
    fn list_saves() -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(SAVES_DIR)
            .map(|dir| {
                dir.filter_map(|e| e.ok())
                    .filter_map(|e| e.file_name().into_string().ok())
                    .filter_map(|f| f.strip_suffix("_save.json").map(String::from))
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names
    }

    pub fn get_client(&mut self) -> &mut Client {
        &mut self.client
    }

    pub fn new(host: &String) -> Metagame {
        let mut config = Config::new();
        config.load_from_file();
        print!("Configuration loaded: {:?}\n", config.options);

        Metagame {
            client: Client::new(host),
            engine: console_engine::ConsoleEngine::init_fill(20).unwrap(),
            state: State::Home,
            focus: Focus::Game,
            game: Game::new(),
            chat: Chat::new(),
            home: SelectLobby::new(vec![
                String::from("Créer un salon"),
                String::from("Rejoindre un salon"),
                String::from("Saves"),
                String::from("Quitter"),
            ]),
            home_layout: Home::new(),
            enter_username: TextInput::new(String::from("Rentre to pseudo ici:"), 25),
            config: config,
            lobby_selector: SelectLobby::new(Vec::new()),
            saves_selector: SelectLobby::new(Vec::new()),
            replay: Replay::new(),
            popup_quit_game: Popup::new(
                "Quoi ?! VoUs VoUlEz QuItTeR lA pArTiE ?!!".to_string(),
                "non".to_string(),
                "oui".to_string(),
            ),
            lobby_creator: TextInput::new("Nom du salon à créer".to_string(), 25),
            in_lobby: InLobby::new("".to_string()),
            username: String::from(""),
            password: String::from(""),
            points: 0,
        }
    }

    pub fn connect(&mut self, username: String, password: String, header: &str) -> bool {
        self.username = username.clone();
        self.password = password.clone();
        self.chat.set_username(&username);
        let req = serde_json::json!({
            "type": "username",
            "header": header,
            "data": serde_json::json!({
                "username": username,
                "password": password,
            })
        })
        .to_string()
            + "$";
        if self.client.send(&req) {
            let mut counter = 0;
            let mut connected = false;
            println!("En attente d'une réponse du serveur...");
            loop {
                match self.client.receive_message() {
                    Some(_s) => {
                        let response = self.client.parse_response(&_s);
                        match response.data["accept"].as_bool() {
                            Some(_c) => connected = _c,
                            None => {}
                        };
                        return connected;
                    }
                    None => {
                        counter += 1;
                        if counter == 1000 {
                            println!("En attente d'une réponse du serveur...");
                            counter = 0;
                        }
                    }
                }
            }
        }
        false
    }

    pub fn main_loop(&mut self) {
        if self.points == 0 {
            let req = serde_json::json!({
                "type": "server",
                "header": "get_points"
            })
            .to_string()
                + "$";
            self.client.send(&req);
        }
        loop {
            self.engine.wait_frame(); // wait for next frame + capture inputs

            if self.handling_events() {
                break;
            }
            self.update();
            self.display();
        }
    }

    fn handling_events(&mut self) -> bool {
        if self.state == State::Home {
            let action = self.home.handling_events(&self.engine);
            if action == String::from("") {
            } else if action == "Quitter" {
                return true;
            } else if action == String::from("Rejoindre un salon") {
                //get la liste des lobby disponibles
                if self.client.send(
                    &"{\"type\": \"lobbies\",\"header\": \"list_available_lobbies\"}$".to_string(),
                ) {
                    self.state = State::ChooseLobby;
                }
            } else if action == "Créer un salon".to_string() {
                self.state = State::CreateLobby;
            } else if action == "Saves" {
                self.saves_selector.set_elements_list(Self::list_saves());
                self.state = State::Saves;
            }

            if self.engine.is_key_pressed(console_engine::KeyCode::Esc) {
                return true; // exits app
            }
        } else if self.state == State::Saves {
            if self.engine.is_key_pressed(console_engine::KeyCode::Esc) {
                self.state = State::Home;
            }
            let name = self.saves_selector.handling_events(&self.engine);
            if name != "" {
                self.replay
                    .load(&name, &format!("{}/{}_save.json", SAVES_DIR, name));
                self.state = State::Replay;
            }
        } else if self.state == State::Replay {
            if self.engine.is_key_pressed(console_engine::KeyCode::Esc) {
                self.state = State::Saves;
            }
            self.replay.handling_events(&self.engine);
        } else if self.state == State::EnterPseudo {
            self.enter_username.handling_events(&self.engine);
            if self.engine.is_key_pressed(console_engine::KeyCode::Esc) {
                return true; // exits app
            }
        } else if self.state == State::CreateLobby {
            self.lobby_creator.handling_events(&self.engine);
            if self.engine.is_key_pressed(console_engine::KeyCode::Esc) {
                self.state = State::Home;
            }
        } else if self.state == State::InLobby {
            if self.engine.is_key_pressed(console_engine::KeyCode::Tab)
                && self.in_lobby.get_creator_privilage()
            {
                if self.focus == Focus::Game {
                    self.focus = Focus::Chat;
                } else {
                    self.focus = Focus::Game;
                }
            }
            if self.focus == Focus::Chat {
                self.chat.handling_events(&self.engine);
            } else {
                self.in_lobby.handling_events(&self.engine);
            }
            if self.engine.is_key_pressed(console_engine::KeyCode::Esc) {
                //envoyer une requête pour quitter le lobby
                let mut req =
                    "{\"type\": \"lobbies\",\"header\": \"quit_lobby\", \"data\": { \"name\": \""
                        .to_string();
                req.push_str(&self.in_lobby.get_name());
                req.push_str("\"}}$");
                if self.client.send(&req) {
                    self.state = State::Home;
                }
            }
        } else if self.state == State::ChooseLobby {
            if self.engine.is_key_pressed(console_engine::KeyCode::Esc) {
                self.state = State::Home;
            }
            let nom_lobby = self.lobby_selector.handling_events(&self.engine);
            if nom_lobby != "".to_string() {
                //demande connection au lobby
                // si demande acceptée, on rentre dans le lobby
                let mut req =
                    "{\"type\": \"lobbies\",\"header\": \"enter_lobby\", \"data\": {\"name\": \""
                        .to_string();
                req.push_str(&nom_lobby);
                req.push_str("\" }}$");
                if self.client.send(&req) {
                    self.game.set_lobby_name(nom_lobby.clone());
                }
            }
        } else if self.state == State::InGame {
            if self.engine.is_key_pressed(console_engine::KeyCode::Esc) {
                self.popup_quit_game.switch_state();
            }
            if self.popup_quit_game.get_state() {
                self.popup_quit_game.handling_events(&self.engine);
            } else {
                if self.engine.is_key_pressed(console_engine::KeyCode::Tab) {
                    if self.focus == Focus::Game {
                        self.focus = Focus::Chat;
                    } else {
                        self.focus = Focus::Game;
                    }
                }
                if self.focus == Focus::Game {
                    self.game.handling_hevents(
                        &mut self.engine,
                        self.in_lobby.get_name(),
                        self.config
                            .get_option("selected_texture")
                            .unwrap()
                            .as_u64()
                            .unwrap() as usize,
                    );
                } else {
                    self.chat.handling_events(&self.engine);
                }
            }
        }
        false
    }

    fn update(&mut self) {
        self.read_server_responses();
        if self.state == State::Home {
            self.home.update();
            self.home_layout.update();
        } else if self.state == State::EnterPseudo {
            self.username = self.enter_username.update();
            if self.username != String::from("") {
                //envoyer au serveur le pseudo
                let mut req =
                    "{\"type\": \"username\",\"header\": \"give_new_username\", \"data\": {\"username\": \""
                        .to_string();
                req.push_str(&self.username);
                req.push_str("\" }}$");
                self.client.send(&req);
                //self.state = State::Home;
            }
        } else if self.state == State::ChooseLobby {
            self.lobby_selector.update();
        } else if self.state == State::CreateLobby {
            let new_lobby_name = self.lobby_creator.update();
            if new_lobby_name != String::from("") {
                let mut req =
                    "{\"type\": \"lobbies\",\"header\": \"create_lobby\", \"data\": {\"name\": \""
                        .to_string();
                req.push_str(&new_lobby_name);
                req.push_str("\" }}$");
                self.client.send(&req);
            }
        } else if self.state == State::InLobby {
            if self.in_lobby.get_try_launch_game() && self.in_lobby.get_creator_privilage() {
                //lancer la partie avec une requête
                let mut req = String::from(
                    "{\"type\": \"game\", \"header\": \"start_game\", \"data\": { \"players\": ",
                );
                req.push_str(&self.in_lobby.get_player_number().to_string());
                req.push_str(" }}$");
                self.client.send(&req);
            }
            self.in_lobby.update();
            self.chat
                .update(&mut self.client, &self.in_lobby.get_name());
        } else if self.state == State::InGame {
            self.game.update();
            match self.game.send_request() {
                Some(_r) => {
                    self.client.send(_r);
                    self.game.clear_pending_request();
                }
                None => {}
            }
            self.chat
                .update(&mut self.client, &self.in_lobby.get_name());
            if self.popup_quit_game.get_state() && self.popup_quit_game.get_enter_pressed() {
                if self.popup_quit_game.get_selection() == 0 {
                    self.popup_quit_game.switch_state();
                } else {
                    let req = serde_json::json!({
                        "type": "server",
                        "header": "get_points"
                    })
                    .to_string()
                        + "$";
                    self.client.send(&req);
                    let mut req =
                        "{\"type\": \"lobbies\",\"header\": \"quit_lobby\", \"data\": { \"name\": \""
                            .to_string();
                    req.push_str(&self.in_lobby.get_name());
                    req.push_str("\"}}$");
                    if self.client.send(&req) {
                        self.state = State::Home;
                        self.in_lobby.reset();
                    }
                }
            }
        }
    }

    fn display(&mut self) {
        self.engine.clear_screen(); // reset the screen
        let left_third = ((self.engine.get_width() / 2) - 15) as i32;
        let top_left = (self.engine.get_height() / 4) as i32;
        if self.state == State::Home {
            self.home
                .display(&mut self.engine, (left_third, top_left + 10));
            self.home_layout
                .display(&mut self.engine, (left_third - 3, top_left * 4 / 15));
            let mut elo_msg = "Aura: ".to_string();
            elo_msg.push_str(&self.points.to_string());
            self.engine.print(left_third + 5, top_left + 7, &elo_msg);
        } else if self.state == State::Saves {
            self.engine.print(
                left_third,
                top_left - 2,
                "Saves (Entree : lire, Echap : retour)",
            );
            if self.saves_selector.is_empty() {
                self.engine.print(left_third, top_left, "Aucune sauvegarde");
            }
            self.saves_selector
                .display(&mut self.engine, (left_third, top_left));
        } else if self.state == State::Replay {
            let texture = self
                .config
                .get_option("selected_texture")
                .and_then(|v| v.as_u64())
                .unwrap_or(0) as usize;
            self.replay
                .display(&mut self.engine, self.game.get_team_colors(), texture);
        } else if self.state == State::EnterPseudo {
            self.enter_username
                .display(&mut self.engine, (left_third, top_left));
        } else if self.state == State::ChooseLobby {
            self.engine
                .print(left_third, top_left, "Liste des lobbies disponibles: ");
            self.lobby_selector
                .display(&mut self.engine, (left_third, top_left));
        } else if self.state == State::CreateLobby {
            self.lobby_creator
                .display(&mut self.engine, (left_third, top_left));
        } else if self.state == State::InLobby {
            self.in_lobby
                .display(&mut self.engine, (left_third - 28, top_left));
            self.chat.display(
                &mut self.engine,
                self.game.get_team_colors(),
                self.focus == Focus::Chat,
            );
        } else if self.state == State::InGame {
            self.game
                .display(&mut self.engine, self.focus == Focus::Game);
            self.chat.display(
                &mut self.engine,
                self.game.get_team_colors(),
                self.focus == Focus::Chat,
            );
            if self.popup_quit_game.get_state() {
                self.popup_quit_game
                    .diplay(&mut self.engine, (left_third - 15, top_left));
            }
        }
        self.engine.draw(); // draw the screen
    }

    fn read_server_responses(&mut self) {
        match self.client.receive_message() {
            Some(raw_response) => {
                if raw_response != String::from("") {
                    let response: Response = self.client.parse_response(&raw_response);
                    match response.request_type.as_str() {
                        "server" => self.read_server_response(response),
                        "username" => self.read_username_server_response(response),
                        "lobbies" => self.read_lobby_server_response(response),
                        "game" => self.read_game_server_response(response),
                        "chat" => self.chat.handle_server(response),
                        _ => {}
                    }
                }
            }
            None => {}
        }
    }

    fn read_server_response(&mut self, response: Response) {
        match response.header.as_str() {
            "points" => {
                self.points = match response.data["points"].as_i64() {
                    Some(_p) => {
                        if _p >= 0 {
                            _p as usize
                        } else {
                            0
                        }
                    }
                    None => 0,
                }
            }
            _ => {}
        }
    }

    fn read_username_server_response(&mut self, response: Response) {
        match response.header.as_str() {
            "is_username_available" => {
                let accepted = match response.data["accept"].as_bool() {
                    Some(_c) => _c,
                    None => false,
                };
                if accepted {
                    self.state = State::Home;
                } else {
                    // gérer la situation où le pseudo n'est pas encore dispo
                }
            }
            _ => {}
        }
    }

    fn read_lobby_server_response(&mut self, response: Response) {
        match response.header.as_str() {
            "list_available_lobbies" => match response.data["lobbies"].as_array() {
                Some(_v) => {
                    let mut v: Vec<String> = Vec::new();
                    for e in _v {
                        match e.as_str() {
                            Some(_s) => v.push(String::from(_s)),
                            None => {}
                        }
                    }
                    self.lobby_selector.set_elements_list(v);
                }
                None => self.lobby_selector.set_elements_list(vec![]),
            },
            "enter_lobby" => match response.data["name"].as_str() {
                Some(_n) => {
                    self.in_lobby.set_creator(false);
                    self.in_lobby.set_name(String::from(_n));
                    self.focus = Focus::Chat;
                    match response.data["lobby_info"]["in_game"].as_bool() {
                        Some(true) => {
                            let false_response = Response {
                                request_type: "game".to_string(),
                                header: "game_is_starting".to_string(),
                                data: Value::from_str(&response.data["lobby_info"].to_string())
                                    .unwrap(),
                            };
                            self.read_game_server_response(false_response);
                        }
                        Some(false) => {
                            self.state = State::InLobby;
                        }
                        None => {
                            self.state = State::InLobby;
                        }
                    };
                    let req = serde_json::json!({
                        "type": "lobbies",
                        "header": "hello_lobby",
                        "data": serde_json::json!({
                            "name": &self.in_lobby.get_name()
                        })
                    })
                    .to_string()
                        + "$";
                    self.client.send(&req);
                }
                None => { //set le nom du lobby en rouge pour signifier une erreur
                }
            },
            "created_lobby" => match response.data["name"].as_str() {
                Some(_n) => {
                    self.in_lobby.set_name(String::from(_n));
                    self.in_lobby.set_creator(true);
                    self.state = State::InLobby;
                }
                None => { //set le nom du lobby en rouge pour signifier une erreur
                }
            },
            "grant_ownership" => match response.data["name"].as_str() {
                //A priori plus utilisé
                Some(_n) => {
                    if self.in_lobby.get_name() == _n[1..(_n.len() - 1)].to_string() {
                        self.in_lobby.set_creator(true);
                    } else {
                        //envoyer une erreur au serveur
                    }
                }
                None => {}
            },
            "quit_lobby" => {
                let mut req =
                    "{\"type\": \"lobbies\",\"header\": \"quit_lobby\", \"data\": { \"name\": \""
                        .to_string();
                req.push_str(&self.in_lobby.get_name());
                req.push_str("\"}}$");
                if self.client.send(&req) {
                    self.state = State::Home;
                    self.in_lobby.reset();
                }
            }
            "update_lobby_info" => match response.data["total_connected"].as_i64() {
                Some(_n) => {
                    if _n >= 0 {
                        self.in_lobby.set_number_connected(_n as usize);
                    }
                }
                None => {}
            },
            _ => {}
        }
    }

    fn read_game_server_response(&mut self, response: Response) {
        match response.header.as_str() {
            "game_is_starting" => {
                // Le serveur refuse de lancer la partie (ex : un seul joueur dans le salon) :
                // on reste dans le salon au lieu de démarrer une partie vide.
                if response.data["accept"].as_bool() == Some(false) {
                    return;
                }
                //reset l'état d'une potentielle partie précédente
                self.game = Game::new();
                self.chat = Chat::new();
                self.chat.set_username(&self.username);
                self.popup_quit_game = Popup::new(
                    "Quoi ?! VoUs VoUlEz QuItTeR lA pArTiE ?!!".to_string(),
                    "non".to_string(),
                    "oui".to_string(),
                );
                self.focus = Focus::Game;

                //initialise réeellement la partie
                let new_color = match response.data["color"].as_i64() {
                    Some(_c) => _c,
                    None => 5, //si au delà de 5, couleur spectateur
                };
                let n: i8 = match response.data["number_player"].as_i64() {
                    Some(_n) => _n as i8,
                    None => 4,
                };
                let size: usize = match response.data["board_size"].as_i64() {
                    Some(_s) => _s as usize,
                    None => 9,
                };
                let x: &Vec<Value> = match response.data["x"].as_array() {
                    Some(_a) => _a,
                    None => &Vec::new(),
                };
                let y: &Vec<Value> = match response.data["y"].as_array() {
                    Some(_a) => _a,
                    None => &Vec::new(),
                };
                let pieces: &Vec<Value> = match response.data["pieces"].as_array() {
                    Some(_a) => _a,
                    None => &Vec::new(),
                };
                let mut new_players: Vec<String> = Vec::new();
                match response.data["players"].as_array() {
                    Some(_pl) => {
                        for p in _pl {
                            match p.as_str() {
                                Some(_s) => {
                                    new_players.push(_s.to_string());
                                }
                                None => {}
                            }
                        }
                    }
                    None => {}
                }

                let mut new_spectators: Vec<String> = Vec::new();
                match response.data["spectators"].as_array() {
                    Some(_pl) => {
                        for p in _pl {
                            match p.as_str() {
                                Some(_s) => {
                                    new_spectators.push(_s.to_string());
                                }
                                None => {}
                            }
                        }
                    }
                    None => {}
                }
                self.game.init_game(
                    new_color as i32,
                    size,
                    n,
                    x,
                    y,
                    pieces,
                    new_players,
                    new_spectators,
                    self.username.clone(),
                );
                self.state = State::InGame
            }
            _ => {
                self.game.handle_server(response);
            }
        }
    }
}
