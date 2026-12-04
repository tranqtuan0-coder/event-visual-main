fn main() {
    let dir = std::env::args().nth(1).expect("dùng: stages <thư mục pdf>");
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).collect();
    files.sort();
    for f in files {
        let b = beo_parser::parse_beo_pdf(&std::fs::read(&f).unwrap()).unwrap();
        let p = beo_parser::parse_stage(&b.technical);
        let fmt = |d: &Option<beo_parser::Dims>| match d {
            Some(d) => format!("{}x{}{}", d.width, d.length, d.height.map(|h| format!("x{h}")).unwrap_or_default()),
            None => "—".into(),
        };
        println!("{} {} | stage={} | catwalk={}", f.file_name().unwrap().to_string_lossy(), b.event_name, fmt(&p.stage), fmt(&p.catwalk));
    }
}
