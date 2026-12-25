use mio::Token;
use mio::net::TcpStream;
use std::collections::HashMap;
use std::io;

pub struct Client {
    pub socket: TcpStream,
    pub buffer: Vec<u8>,
    pub outgoing: Vec<u8>,
    pub sent: usize,
    pub token: Token,
    pub connection_state: bool,
    pub username: String,
}

impl Client {
    pub fn new(socket: TcpStream, token: Token) -> Client {
        Client {
            socket: socket,
            buffer: Vec::new(),
            outgoing: Vec::new(),
            sent: 0,
            token: token,
            connection_state: false,
            username: "".to_string(),
        }
    }
}

pub struct Clients {
    pub list: HashMap<Token, Client>,
}

impl Clients {
    pub fn new() -> Clients {
        Clients {
            list: HashMap::new(),
        }
    }

    pub fn insert(&mut self, token: Token, client: Client) {
        self.list.insert(token, client);
    }

    pub fn get_connection_value(&self, token: &Token) -> bool {
        match self.list.get(token) {
            Some(_c) => _c.connection_state,
            None => false,
        }
    }

    pub fn get_username(&self, token: &Token) -> Option<String> {
        match self.list.get(token) {
            Some(_c) => return Some(_c.username.clone()),
            None => return None,
        }
    }

    pub fn set_client_connection_state(
        &mut self,
        token: &Token,
        state: bool,
        username: String,
    ) -> io::Result<()> {
        match self.list.get_mut(token) {
            Some(_c) => {
                _c.connection_state = state;
                _c.username = username;
            }
            None => {
                return Err(io::Error::new(io::ErrorKind::NotFound, "Client not found"));
            }
        };
        Ok(())
    }
}
