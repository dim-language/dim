use std::path::PathBuf;

fn main() {
    // `dim-mac jalur/ke/main.dim` langsung membuka file itu.
    dim_mac::run(std::env::args_os().nth(1).map(PathBuf::from));
}
