use std::process::ExitCode;

// mimalloc handles a server's many small, short-lived allocations across threads faster than the system allocator...
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() -> ExitCode {
    // The framework builds the runtime itself, and `std` gives its threads this size.
    // SAFETY: nothing has started a thread yet, so nothing reads the environment meanwhile.
    unsafe { std::env::set_var("RUST_MIN_STACK", app::THREAD_STACK_BYTES.to_string()) };

    app::configure().run()
}
