fn main() {
    let path = std::env::args().nth(1).expect("dùng: dump <file.pdf>");
    let bytes = std::fs::read(path).unwrap();
    for it in beo_parser::layout::extract_items(&bytes).unwrap() {
        println!("{}\t{:.0}\t{:.0}\t{:.0}\t{}", it.page, it.x0, it.x1, it.y, it.text);
    }
}
