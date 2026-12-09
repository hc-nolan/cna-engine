fn main() {
    let dir = std::fs::read_dir("games").expect("games dir");
    let mut files: Vec<String> = dir
        .filter_map(|e| e.ok())
        .map(|e| format!("games/{}", e.file_name().to_string_lossy()))
        .filter(|f| f.ends_with(".json"))
        .collect();
    files.sort();
    for f in files {
        let text = std::fs::read_to_string(&f).expect("read");
        let record: cna_models::GameRecord = serde_json::from_str(&text).expect("parse");
        let mut frames = 0usize;
        match cna_models::replay(&record, |_fr| frames += 1) {
            Ok(r) => println!(
                "{f}: OK — {} events, {} decisions, {} frames, {} refusals",
                r.events.len(),
                record.decisions.len(),
                frames,
                record.rejected_actions()
            ),
            Err(e) => println!("{f}: FAILED — {e}"),
        }
    }
}
