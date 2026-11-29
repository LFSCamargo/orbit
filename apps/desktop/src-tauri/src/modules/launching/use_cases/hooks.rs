//! Runs every provider's session hooks at each point of a session.
use crate::modules::launching::adapters::session_hooks;
use crate::modules::launching::structs::ports::SessionHost;

pub fn before_wine_launch() {
    session_hooks()
        .iter()
        .for_each(|hooks| hooks.before_wine_launch());
}

pub fn on_session_tick(tick: u64, host: Option<&SessionHost>) {
    session_hooks()
        .iter()
        .for_each(|hooks| hooks.on_tick(tick, host));
}

pub fn after_session(host: Option<&SessionHost>) {
    session_hooks()
        .iter()
        .for_each(|hooks| hooks.after_session(host));
}

pub fn exit_message(code: i32) -> String {
    session_hooks()
        .iter()
        .find_map(|hooks| hooks.exit_message(code))
        .unwrap_or_else(|| {
            format!("The game exited with code {code}. Open Compatibility diagnostics for details.")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_exit_codes_get_the_generic_message() {
        assert!(exit_message(1).contains("code 1"));
        assert!(exit_message(53).contains("Steam was not ready"));
    }
}
