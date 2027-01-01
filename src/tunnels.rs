use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader};
use std::net::{TcpListener, UdpSocket};
use std::process::{Child, Stdio};
use std::sync::Arc;

use crate::cli::Cli;
use crate::term;

const PORT_MIN: u16 = 46100;
const PORT_MAX: u16 = 46999;
const PORT_ATTEMPTS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocol {
    Tcp,
    Udp,
    Http,
    Kubernetes,
}

impl Protocol {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tcp => "tcp",
            Self::Udp => "udp",
            Self::Http => "http",
            Self::Kubernetes => "kubernetes",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ready {
    pub resource: String,
    pub addr: String,
    pub protocol: Protocol,
    pub command: Option<String>,
}

fn loopback_port(addr: &str) -> bool {
    addr.strip_prefix("127.0.0.1:")
        .and_then(|port| port.parse::<u16>().ok())
        .is_some_and(|port| port > 0)
}

pub fn parse_ready(line: &str) -> Option<Ready> {
    let (resource, rest) = line.trim().split_once(" → ")?;
    if !term::valid_name(resource) {
        return None;
    }
    let (addr, protocol) = if let Some(addr) = rest.strip_suffix(" (http)") {
        let host = addr.strip_prefix("http://")?;
        if !loopback_port(host) {
            return None;
        }
        (addr, Protocol::Http)
    } else {
        let (addr, protocol) = rest
            .strip_suffix(" (kubernetes)")
            .map(|addr| (addr, Protocol::Kubernetes))
            .or_else(|| {
                rest.strip_suffix(" (tcp)")
                    .map(|addr| (addr, Protocol::Tcp))
            })
            .or_else(|| {
                rest.strip_suffix(" (udp)")
                    .map(|addr| (addr, Protocol::Udp))
            })?;
        if !loopback_port(addr) {
            return None;
        }
        (addr, protocol)
    };
    Some(Ready {
        resource: resource.to_string(),
        addr: addr.to_string(),
        protocol,
        command: None,
    })
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tunnel {
    pub id: u64,
    pub server: String,
    pub resource: String,
    pub addr: Option<String>,
    pub protocol: Protocol,
    pub command: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TunnelEvent {
    Ready {
        id: u64,
        addr: String,
        protocol: Protocol,
        command: Option<String>,
    },
    Closed {
        id: u64,
        last_stderr: String,
    },
}

struct Entry {
    tunnel: Tunnel,
    child: Child,
    stopping: bool,
    port: u16,
}

pub struct Tunnels {
    next_id: u64,
    tunnels: HashMap<u64, Entry>,
    send: Arc<dyn Fn(TunnelEvent) + Send + Sync>,
}

impl Tunnels {
    pub fn new(send: impl Fn(TunnelEvent) + Send + Sync + 'static) -> Self {
        Self {
            next_id: 1,
            tunnels: HashMap::new(),
            send: Arc::new(send),
        }
    }

    pub fn start(&mut self, cli: &Cli, server: &str, resource: &str) -> Result<u64, String> {
        if !term::valid_server(server) {
            return Err("invalid server".to_string());
        }
        if !term::valid_name(resource) {
            return Err("invalid resource name".to_string());
        }
        if self
            .tunnels
            .values()
            .any(|entry| entry.tunnel.server == server && entry.tunnel.resource == resource)
        {
            return Err(format!("tunnel {resource} is already running"));
        }
        let used: HashSet<u16> = self.tunnels.values().map(|entry| entry.port).collect();
        let port = pick_port(&used, random_port, local_port_available)?;
        let target = format!("{port}:{resource}");
        let mut command = cli.command(Some(server), &["connect", &target]);
        command.stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = command.spawn().map_err(|err| err.to_string())?;
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        let id = self.next_id;
        self.next_id += 1;
        self.tunnels.insert(
            id,
            Entry {
                tunnel: Tunnel {
                    id,
                    server: server.to_string(),
                    resource: resource.to_string(),
                    addr: None,
                    protocol: Protocol::Tcp,
                    command: None,
                },
                child,
                stopping: false,
                port,
            },
        );

        let stderr_thread = std::thread::spawn(move || {
            let Some(stderr) = stderr else {
                return String::new();
            };
            BufReader::new(stderr)
                .lines()
                .map_while(Result::ok)
                .filter(|line| !line.trim().is_empty())
                .last()
                .unwrap_or_default()
        });
        let send = Arc::clone(&self.send);
        std::thread::spawn(move || {
            if let Some(stdout) = stdout {
                let mut lines = BufReader::new(stdout).lines().map_while(Result::ok);
                while let Some(line) = lines.next() {
                    let Some(mut ready) = parse_ready(&line) else {
                        continue;
                    };
                    if matches!(ready.protocol, Protocol::Http | Protocol::Kubernetes)
                        && let Some(next) = lines.next()
                    {
                        let next = next.trim();
                        let wanted = match ready.protocol {
                            Protocol::Http => next.starts_with("curl -H \"X-Werbot-Session: "),
                            Protocol::Kubernetes => next.starts_with("kubectl --kubeconfig \""),
                            _ => false,
                        };
                        if wanted {
                            ready.command = Some(next.to_string());
                        }
                    }
                    send(TunnelEvent::Ready {
                        id,
                        addr: ready.addr,
                        protocol: ready.protocol,
                        command: ready.command,
                    });
                    for _ in lines.by_ref() {}
                    break;
                }
            }
            let last_stderr = stderr_thread.join().unwrap_or_default();
            send(TunnelEvent::Closed { id, last_stderr });
        });
        Ok(id)
    }

    pub fn stop(&mut self, id: u64) {
        let Some(entry) = self.tunnels.get_mut(&id) else {
            return;
        };
        entry.stopping = true;
        #[cfg(unix)]
        let _ = unsafe { libc::kill(entry.child.id() as i32, libc::SIGINT) };
        #[cfg(windows)]
        let _ = entry.child.kill();
    }

    pub fn stop_all(&mut self) {
        let ids: Vec<u64> = self.tunnels.keys().copied().collect();
        for id in ids {
            self.stop(id);
        }
        for (_, mut entry) in self.tunnels.drain() {
            let _ = entry.child.wait();
        }
    }

    pub fn on_event(&mut self, ev: &TunnelEvent) -> Option<(String, String)> {
        match ev {
            TunnelEvent::Ready {
                id,
                addr,
                protocol,
                command,
            } => {
                if let Some(entry) = self.tunnels.get_mut(id) {
                    entry.tunnel.addr = Some(addr.clone());
                    entry.tunnel.protocol = *protocol;
                    entry.tunnel.command = command.clone();
                }
                None
            }
            TunnelEvent::Closed { id, last_stderr } => {
                let mut entry = self.tunnels.remove(id)?;
                let _ = entry.child.wait();
                if entry.stopping {
                    None
                } else {
                    Some((entry.tunnel.resource, last_stderr.clone()))
                }
            }
        }
    }

    pub fn list(&self) -> Vec<Tunnel> {
        let mut tunnels: Vec<Tunnel> = self
            .tunnels
            .values()
            .map(|entry| entry.tunnel.clone())
            .collect();
        tunnels.sort_by_key(|tunnel| tunnel.id);
        tunnels
    }
}

fn random_port() -> Result<u32, String> {
    getrandom::u32().map_err(|err| format!("random port: {err}"))
}

fn pick_port(
    used: &HashSet<u16>,
    mut random: impl FnMut() -> Result<u32, String>,
    mut available: impl FnMut(u16) -> bool,
) -> Result<u16, String> {
    let span = u64::from(PORT_MAX - PORT_MIN) + 1;
    let zone = (u64::from(u32::MAX) + 1) / span * span;
    for _ in 0..PORT_ATTEMPTS {
        let value = u64::from(random()?);
        if value >= zone {
            continue;
        }
        let port = PORT_MIN + (value % span) as u16;
        if used.contains(&port) || !available(port) {
            continue;
        }
        return Ok(port);
    }
    Err(format!("no free local port in {PORT_MIN}-{PORT_MAX}"))
}

fn local_port_available(port: u16) -> bool {
    let tcp = TcpListener::bind(("127.0.0.1", port));
    let udp = UdpSocket::bind(("127.0.0.1", port));
    tcp.is_ok() && udp.is_ok()
}

#[cfg(test)]
#[path = "tunnels/tests.rs"]
mod tests;
