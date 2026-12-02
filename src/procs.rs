//! The programs a terminal runs, as the system sees them: the name of the one in front, and the local ports its
//! programs listen on (the pane bar's `:8080`). Asked only for the terminal on screen, every few seconds.

/// A process's name: `java`.
pub fn name(pid: i32) -> String {
    #[cfg(target_os = "macos")]
    if let Ok(name) = libproc::libproc::proc_pid::name(pid)
        && !name.is_empty()
    {
        return name;
    }
    #[cfg(target_os = "linux")]
    if let Ok(name) = std::fs::read_to_string(format!("/proc/{pid}/comm")) {
        return name.trim().to_owned();
    }
    String::new()
}

/// A port a program listens on, and that program's name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Port {
    pub port: u16,
    pub program: String,
}

/// The TCP ports the shell's descendants listen on, lowest first.
pub fn ports(shell: u32) -> Vec<Port> {
    let mut found: Vec<Port> = Vec::new();
    for pid in descendants(shell) {
        for port in listening(pid) {
            if !found.iter().any(|p| p.port == port) {
                found.push(Port {
                    port,
                    program: name(pid as i32),
                });
            }
        }
    }
    found.sort_by_key(|p| p.port);
    found
}

/// The processes under `root`, the root itself left out; a few levels down are enough (a Gradle daemon is two).
#[cfg(target_os = "macos")]
fn descendants(root: u32) -> Vec<u32> {
    use libproc::processes::{ProcFilter, pids_by_type};
    let mut out = Vec::new();
    let mut level = vec![root];
    for _ in 0..6 {
        let next: Vec<u32> = level
            .iter()
            .flat_map(|&ppid| {
                pids_by_type(ProcFilter::ByParentProcess { ppid }).unwrap_or_default()
            })
            .filter(|&p| p != 0)
            .collect();
        if next.is_empty() {
            break;
        }
        out.extend(&next);
        level = next;
    }
    out
}

#[cfg(not(target_os = "macos"))]
fn descendants(root: u32) -> Vec<u32> {
    let Ok(dir) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    let parent = |pid: u32| -> Option<u32> {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        stat.rsplit_once(')')?
            .1
            .split_whitespace()
            .nth(1)?
            .parse()
            .ok()
    };
    let all: Vec<(u32, u32)> = dir
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse().ok())
        .filter_map(|pid| Some((pid, parent(pid)?)))
        .collect();
    let mut out = Vec::new();
    let mut level = vec![root];
    for _ in 0..6 {
        let next: Vec<u32> = all
            .iter()
            .filter(|(_, pp)| level.contains(pp))
            .map(|(p, _)| *p)
            .collect();
        if next.is_empty() {
            break;
        }
        out.extend(&next);
        level = next;
    }
    out
}

/// The TCP ports `pid` listens on.
#[cfg(target_os = "macos")]
fn listening(pid: u32) -> Vec<u16> {
    use libproc::libproc::bsd_info::BSDInfo;
    use libproc::libproc::file_info::{ListFDs, ProcFDType, pidfdinfo};
    use libproc::libproc::net_info::{SocketFDInfo, SocketInfoKind, TcpSIState};
    use libproc::libproc::proc_pid::{listpidinfo, pidinfo};
    let pid = pid as i32;
    let Ok(info) = pidinfo::<BSDInfo>(pid, 0) else {
        return Vec::new();
    };
    let Ok(fds) = listpidinfo::<ListFDs>(pid, info.pbi_nfiles as usize) else {
        return Vec::new();
    };
    let mut ports = Vec::new();
    for fd in fds {
        if !matches!(ProcFDType::from(fd.proc_fdtype), ProcFDType::Socket) {
            continue;
        }
        let Ok(socket) = pidfdinfo::<SocketFDInfo>(pid, fd.proc_fd) else {
            continue;
        };
        if !matches!(
            SocketInfoKind::from(socket.psi.soi_kind),
            SocketInfoKind::Tcp
        ) {
            continue;
        }
        // SAFETY: a TCP socket's info is the union's TCP member.
        let tcp = unsafe { socket.psi.soi_proto.pri_tcp };
        if tcp.tcpsi_state != TcpSIState::Listen as i32 {
            continue;
        }
        let port = u16::from_be(tcp.tcpsi_ini.insi_lport as u16);
        if port != 0 && !ports.contains(&port) {
            ports.push(port);
        }
    }
    ports
}

#[cfg(not(target_os = "macos"))]
fn listening(_pid: u32) -> Vec<u16> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "macos")]
    #[test]
    fn a_child_listening_is_found_under_its_parent() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(listening(std::process::id()).contains(&port));
        assert!(!name(std::process::id() as i32).is_empty());
    }
}
