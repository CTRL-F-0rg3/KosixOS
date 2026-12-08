use std::env;
use std::fs;
use std::process::exit;

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() != 4 {
        eprintln!("usage: svgvec <logo.svg> <width> <out.h>");
        exit(2);
    }
    let svg = fs::read_to_string(&args[1]).unwrap_or_else(|e| {
        eprintln!("svgvec: {}: {e}", args[1]);
        exit(1);
    });
    let width: i32 = args[2].parse().unwrap_or_else(|_| {
        eprintln!("svgvec: bad width {}", args[2]);
        exit(2);
    });
    let doc = svgvec::parse(&svg);
    if doc.shapes.is_empty() || doc.width <= 0.0 {
        eprintln!("svgvec: {}: no drawable shapes", args[1]);
        exit(1);
    }
    let header = svgvec::c_header(&doc, width);
    if fs::read_to_string(&args[3]).ok().as_deref() != Some(header.as_str()) {
        fs::write(&args[3], header).unwrap_or_else(|e| {
            eprintln!("svgvec: {}: {e}", args[3]);
            exit(1);
        });
    }
}
