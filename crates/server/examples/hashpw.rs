//! Helper: print an argon2id PHC hash for seeding a panel user.
fn main() {
    let pw = std::env::args().nth(1).expect("usage: hashpw <password>");
    println!("{}", xui_core::auth::hash_password(&pw).expect("hash"));
}
