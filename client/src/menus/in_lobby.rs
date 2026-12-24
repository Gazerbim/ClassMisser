use console_engine::{ConsoleEngine, KeyCode};

pub struct InLobby {
    name: String,
    creator: bool,
    player_number: i32,
    try_launch_game: bool,
    number_connected: usize,
}

impl InLobby {
    pub fn new(name: String) -> InLobby {
        InLobby {
            name: name,
            creator: false,
            player_number: 4,
            try_launch_game: false,
            number_connected: 1,
        }
    }

    pub fn reset(&mut self) {
        self.name = "".to_string();
        self.creator = false;
    }

    pub fn set_name(&mut self, new_name: String) {
        self.name = new_name.clone();
    }

    pub fn get_name(&self) -> String {
        self.name.clone()
    }

    pub fn get_creator_privilage(&self) -> bool {
        self.creator
    }

    pub fn set_creator(&mut self, privilage: bool) {
        self.creator = privilage;
    }

    pub fn get_player_number(&self) -> i32 {
        self.player_number
    }

    pub fn get_try_launch_game(&self) -> bool {
        self.try_launch_game
    }

    pub fn set_number_connected(&mut self, n: usize) {
        self.number_connected = n;
    }

    pub fn handling_events(&mut self, e: &ConsoleEngine) {
        if self.creator {
            if e.is_key_pressed(KeyCode::Right) && self.player_number < 4 {
                self.player_number += 1;
            }
            if e.is_key_pressed(KeyCode::Left) && self.player_number > 2 {
                self.player_number -= 1;
            }
            if e.is_key_pressed(KeyCode::Enter) {
                self.try_launch_game = true;
            }
        }
    }

    pub fn update(&mut self) {
        self.try_launch_game = false;
    }

    pub fn display(&self, e: &mut console_engine::ConsoleEngine, top_left: (i32, i32)) {
        let mut text = "Dans le salon nommé ".to_string();
        text.push_str(&self.name);
        text.push_str(" !");
        e.print(top_left.0, top_left.1, &text);
        let mut text = "Nombre de joueurs connectés: ".to_string();
        text.push_str(&self.number_connected.to_string());
        e.print(top_left.0 - 4, top_left.1 + 2, &text);
        if self.creator {
            let msg =
                "Séléctionner le nombre de joueurs (les autres seront spectateurs):".to_string();
            let mut number_players = "< ".to_string();
            number_players.push_str(&self.player_number.to_string());
            number_players.push_str(&" >");
            e.print(
                top_left.0 + (text.len() / 2) as i32 - (msg.len() / 2) as i32,
                top_left.1 + 5,
                &msg,
            );
            e.print(
                top_left.0 + (text.len() / 2) as i32 - 3,
                top_left.1 + 7,
                &number_players,
            );
        }
    }
}
