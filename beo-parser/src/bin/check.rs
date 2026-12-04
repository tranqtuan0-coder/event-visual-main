fn main() {
    let dir = std::env::args().nth(1).expect("dùng: check <thư mục chứa pdf>");
    let mut files: Vec<_> = std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok()).map(|e| e.path()).collect();
    files.sort();
    for f in files {
        let bytes = std::fs::read(&f).unwrap();
        print!("{} ", f.file_name().unwrap().to_string_lossy());
        match beo_parser::parse_beo_pdf(&bytes) {
            Ok(b) => println!(
                "| {} | {} | {} | loc={} | setup={:?} | ev={:?}-{:?} | guide={}B tech={}B | rev={} | W:{:?}",
                b.event_date, b.event_type, b.event_name, b.location, b.setup_start, b.event_start, b.event_end,
                b.guide_info.len(), b.technical.len(), b.revision, b.warnings
            ),
            Err(e) => println!("LỖI {e}"),
        }
    }
}
