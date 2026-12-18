use std::io::{self, BufRead};
fn main() {
    let mut session = typesetting_lab::Session::default();
    for line in io::stdin().lock().lines().map_while(Result::ok) {
        println!("{}", session.request(line.as_bytes()));
    }
}
