// Ícono del ejecutable: GPUI usa el recurso ICON con id 1 para la ventana y la barra de tareas.
fn main() {
    println!("cargo:rerun-if-changed=assets/app.ico");
    embed_resource::compile("assets/app.rc", embed_resource::NONE).manifest_optional().unwrap();
}
