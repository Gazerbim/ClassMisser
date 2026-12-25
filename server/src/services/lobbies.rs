use log::{debug, error, info};
use mio::Token;
use serde_json::{Number, Value};
use std::collections::HashMap;

use crate::services::{
    chat::Chat,
    clients::Clients,
    game::Game,
    lobby::{Lobby, PlayerState},
};

pub struct Lobbies {
    pub list: HashMap<usize, Lobby>,
    pub availables_ids_for_lobby: Vec<usize>,
}

impl Lobbies {
    pub fn new() -> Lobbies {
        Lobbies {
            list: HashMap::new(),
            availables_ids_for_lobby: Vec::new(),
        }
    }

    pub fn add_player(&mut self, token: Token, lobby: usize) -> bool {
        match self.list.get_mut(&lobby) {
            Some(_l) => {
                _l.add_player(token);
                true
            }
            None => false,
        }
    }

    pub fn get_player_lobby_id(&self, player: Token) -> i32 {
        for k in self.list.keys() {
            if self.list[k].is_player_in_game(player) {
                return *k as i32;
            }
        }
        -1
    }

    pub fn get_clients_from_lobby(&self, id: usize) -> Vec<Token> {
        match self.list.get(&id) {
            Some(_l) => _l.get_all_players(),
            None => {
                error!("Lobby with id {} not found...", id);
                Vec::new()
            }
        }
    }

    pub fn get_spectators_from_lobby(&self, id: usize) -> Vec<Token> {
        match self.list.get(&id) {
            Some(_l) => _l.get_spectators(),
            None => {
                error!("Lobby with id {} not found...", id);
                Vec::new()
            }
        }
    }

    pub fn get_lobby_id_by_name(&self, name: &String) -> Option<usize> {
        for k in self.list.keys() {
            if self.list.get(k).unwrap().name == *name {
                return Some(k.clone());
            }
        }
        None
    }

    pub fn get_lobby_name_by_id(&self, id: usize) -> Option<String> {
        for k in self.list.keys() {
            if *k == id {
                return Some(self.list.get(k).unwrap().name.clone());
            }
        }
        None
    }

    pub fn remove_player_from_lobby(
        &mut self,
        player_token: &Token,
        clients: &Clients,
        lobby_name: String,
    ) -> (&str, &str, Value) {
        let mut type_response = "";
        let mut response_header = "";
        let mut data_value: Value = serde_json::json!({});
        let mut lobby_name_to_delete = "".to_string();
        for l in self.list.values_mut() {
            if l.name == lobby_name {
                let old_player_playing = l.game.get_player_playing();
                let removed_index = l.remove_player(&player_token);
                let mut players: Vec<String> = Vec::new();
                let mut spectators: Vec<String> = Vec::new();
                for t in l.get_players() {
                    let username = match clients.get_username(&t) {
                        Some(_u) => _u,
                        None => "disconnected".to_string(),
                    };
                    players.push(username);
                }
                for t in l.get_spectators() {
                    let username = match clients.get_username(&t) {
                        Some(_u) => _u,
                        None => "disconnected".to_string(),
                    };
                    spectators.push(username);
                }
                let mut player_playing: i8 = -1;
                if old_player_playing != l.game.get_player_playing() {
                    player_playing = l.game.get_player_playing();
                }
                if l.is_lobby_empty() {
                    lobby_name_to_delete = l.name.clone();
                    //pas besoin de massage, plus de joueurs dans le lobby
                } else {
                    if l.lobby_is_in_game() {
                        data_value = serde_json::json!({ "new_players": players, "new_spectators": spectators, "player_playing": player_playing});
                        response_header = "update_players";
                        type_response = "game";
                    } else if l.get_lobby_winner() == -1 {
                        if removed_index == 0 {
                            //si on n'est pas en jeux, le joueur d'inexe 0 est l'owner
                            // si l'owner quitte son propre lobby avant que la partie ne soit lancée, on supprime le lobby
                            // car trop galère de récupérer les pseudos pour un nouvel owner
                            data_value = serde_json::json!({"action": "quit_lobby"});
                            response_header = "quit_lobby";
                            type_response = "lobbies";
                        } else {
                            data_value = serde_json::json!({"total_connected": &l.get_number_players_in_lobby()});
                            response_header = "update_lobby_info";
                            type_response = "lobbies";
                        }
                    }
                }
                break;
            }
        }
        if lobby_name_to_delete != "".to_string() {
            self.delete_lobby_by_name(lobby_name_to_delete);
        }
        (type_response, response_header, data_value)
    }

    pub fn player_disconnection(
        &mut self,
        player_token: &Token,
        clients: &Clients,
    ) -> Vec<(usize, String)> {
        //on déconnecte les joueur de tous les lobbies dans lesquel il pourrait être
        // à priori, un joueur n'est que dans un lobby
        // mais
        // 1) les erreurs arrivent
        // 2) Le profs aimerais qu'on puisse jouer plusieurs partie à la fois. Je ne sais pas si on le fera, mais c'est déjà ca de fait
        // (c'est pas du tout psk j'ai oublié pourquoi j'ai fait ça il y a deux semaines)
        let affected_lobbies: Vec<usize> = self
            .list
            .keys()
            .filter(|k| self.list.get(k).unwrap().is_player_in_game(*player_token))
            .cloned()
            .collect();
        let mut return_messages: Vec<(usize, String)> = Vec::new();
        for k in affected_lobbies {
            //let lobby = self.list.get_mut(&k).unwrap();
            match self.get_lobby_name_by_id(k) {
                Some(_name) => {
                    let (t, h, v) = self.remove_player_from_lobby(player_token, clients, _name);
                    let message = serde_json::json!({
                        "type": t,
                        "header": h,
                        "data": serde_json::json!(v)
                    })
                    .to_string()
                        + "$";
                    return_messages.push((k, message));
                }
                None => {}
            }
        }

        return return_messages;
    }

    pub fn start_game_by_lobby_id(
        &mut self,
        id: usize,
        number_team: i8,
        board_size: usize,
    ) -> (Vec<usize>, Vec<usize>, Vec<i8>) {
        match self.list.get_mut(&id) {
            Some(_l) => _l.start_game(number_team, board_size),
            None => {
                error!("Lobby not found to start the game");
                (Vec::new(), Vec::new(), Vec::new())
            }
        }
    }

    pub fn delete_lobby_by_name(&mut self, name: String) {
        info!("removing lobby {}", &name);
        let to_remove: Vec<usize> = self
            .list
            .keys()
            .filter(|k| self.list.get(k).unwrap().name == name)
            .cloned()
            .collect();
        self.availables_ids_for_lobby.extend(&to_remove);
        for k in to_remove {
            self.list.remove(&k);
        }
    }

    pub fn handle_request(
        &mut self,
        sender: Token,
        header: &str,
        data: &Value,
        clients: &Clients,
    ) -> (String, String) {
        let mut broadcast = "".to_string();
        let mut type_response = "lobbies";
        let mut response_header = "";
        let response_data: Value = match header {
            "list_available_lobbies" => {
                let mut lobby_list: Vec<String> = Vec::new();
                for k in self.list.keys() {
                    match self.list.get(k) {
                        Some(l) => lobby_list.push(l.name.clone()),
                        None => {}
                    }
                }
                response_header = "list_available_lobbies";
                serde_json::json!({
                    "lobbies": lobby_list,
                })
            }

            "create_lobby" => {
                //check if the name is already taken
                if self
                    .get_lobby_id_by_name(
                        &data["name"].to_string().clone()[1..data["name"].to_string().len() - 1]
                            .to_string(),
                    )
                    .is_some()
                {
                    response_header = "error";
                    return (
                        "".to_string(),
                        serde_json::json!({
                            "type": "lobbies",
                            "header": response_header,
                            "data": serde_json::json!({"message": "Lobby name already taken"}),
                        })
                        .to_string()
                            + "$",
                    );
                }
                let mut new_id = self.list.len();
                if self.availables_ids_for_lobby.len() > 0 {
                    new_id = self.availables_ids_for_lobby[0];
                    self.availables_ids_for_lobby.remove(0);
                }
                self.list.insert(
                    new_id,
                    Lobby {
                        name: data["name"].to_string().clone()
                            [1..(data["name"].to_string().len() - 1)]
                            .to_string(),
                        list_players: vec![sender],
                        in_game: false,
                        owner: sender,
                        game: Game::empty(),
                        chat: Chat::new(),
                        number_of_players: 0,
                        player_states: Vec::new(),
                    },
                );
                response_header = "created_lobby";

                let name = data["name"].to_string();
                serde_json::json!({
                    "name": name.clone()[1..(name.len() - 1)].to_string()
                })
            }
            "enter_lobby" => {
                let mut added = String::from("");
                let mut lobby_info = serde_json::json!({
                    "in_game": false,
                });
                for l in self.list.values_mut() {
                    if l.name
                        == data["name"].to_string().clone()[1..(data["name"].to_string().len() - 1)]
                            .to_string()
                    {
                        let mut already_in = false;
                        for p in l.list_players.iter() {
                            if *p == sender {
                                already_in = true;
                                break;
                            }
                        }
                        if !already_in {
                            let player_color = l.add_player(sender);
                            let name = data["name"].to_string();
                            added = name.clone()[1..(name.len() - 1)].to_string();
                            lobby_info = l.get_lobby_info(clients);
                            if l.lobby_is_in_game() {
                                //lobby_info = l.get_lobby_info(clients);
                                lobby_info["color"] = Value::Number(
                                    Number::from_f64(player_color as f64)
                                        .unwrap_or(Number::from(5)),
                                );
                            }
                        }
                    }
                }
                response_header = "enter_lobby";
                serde_json::json!({"name": added, "lobby_info": lobby_info })
            }
            "quit_lobby" => {
                let mut data_value: Value = serde_json::json!({});
                let name = data["name"].to_string();
                let name = name.clone()[1..name.len() - 1].to_string();
                let t;
                let h;
                (t, h, data_value) = self.remove_player_from_lobby(&sender, clients, name.clone());
                if t != "" {
                    type_response = t;
                    response_header = h;
                    broadcast = name.clone();
                }
                data_value
            }
            "hello_lobby" => {
                let mut data_value: Value = serde_json::json!({});
                let name = data["name"].to_string();
                let name = name.clone()[1..name.len() - 1].to_string();
                for l in self.list.values_mut() {
                    if l.name == name {
                        broadcast = l.name.clone();
                        let mut players: Vec<String> = Vec::new();
                        let mut spectators: Vec<String> = Vec::new();
                        for t in l.get_players() {
                            let username = match clients.get_username(&t) {
                                Some(_u) => _u,
                                None => "disconnected".to_string(),
                            };
                            players.push(username);
                        }
                        for t in l.get_spectators() {
                            let username = match clients.get_username(&t) {
                                Some(_u) => _u,
                                None => "disconnected".to_string(),
                            };
                            spectators.push(username);
                        }
                        if l.lobby_is_in_game() {
                            type_response = "game";
                            response_header = "update_players";
                            data_value = serde_json::json!({ "new_players": players, "new_spectators": spectators});
                        } else {
                            response_header = "update_lobby_info";
                            data_value = serde_json::json!({ "total_connected": players.len() + spectators.len() });
                        }
                        break;
                    }
                }
                data_value
            }
            _ => serde_json::json!({}),
        };
        if response_data == serde_json::json!({}) {
            return ("".to_string(), String::from(""));
        }
        (
            broadcast,
            serde_json::json!({
                "type": type_response,
                "header": response_header,
                "data": response_data,
            })
            .to_string()
                + "$",
        )
    }
}
