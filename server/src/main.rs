mod server;

pub mod services;

fn main() {
    env_logger::init();
    let mut server = server::Server::new(9001);
    server.start_server().unwrap();
}
