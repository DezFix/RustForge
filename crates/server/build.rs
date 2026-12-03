// Веб-интерфейс вшивается в бинарник: пересобираем сервер, когда меняется web/dist.
fn main() {
    println!("cargo:rerun-if-changed=../../web/dist");
}
