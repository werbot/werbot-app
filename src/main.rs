// The tray event loop wires these modules in Task B7; tests use them before that.
#![allow(dead_code)]

mod autostart;
mod cli;
mod config;
mod instance;
mod notify;
mod poll;
mod term;
mod tunnels;

fn main() {}
