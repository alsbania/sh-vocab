mod app;
mod audio;
mod models;
mod session;
mod srs;
mod storage;

fn main() {
    console_error_panic_hook::set_once();
    leptos::mount::mount_to_body(app::App);
}
