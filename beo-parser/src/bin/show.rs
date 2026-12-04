fn main() {
    let path = std::env::args().nth(1).expect("dùng: show <file.pdf>");
    let b = beo_parser::parse_beo_pdf(&std::fs::read(path).unwrap()).unwrap();
    println!("{}", serde_json::to_string_pretty(&b).unwrap());
}
