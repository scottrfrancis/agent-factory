//! `af-remote`: the forced command on BladeRunner14's SSH key for dev (ADR-0014). It takes no
//! arguments and reads its one request from `SSH_ORIGINAL_COMMAND`; see
//! [`controller::af_remote`].

fn main() -> std::process::ExitCode {
    std::process::ExitCode::from(controller::af_remote::main())
}
