fn main() {
    let text = std::fs::read_to_string("input.txt").expect("read input.txt");
    println!("{}", common::password2(&common::parse(&text)));
}
