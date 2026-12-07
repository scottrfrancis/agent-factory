use std::io::Read;

fn main() {
    let mut input = String::new();
    std::fs::File::open("input.txt")
        .expect("open input.txt")
        .read_to_string(&mut input)
        .expect("read input.txt");
    let ids = common::parse_ids(&input);
    println!("{}", common::bottom_k_product(&ids, 3));
}
