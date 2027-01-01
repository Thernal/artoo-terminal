//! The programs a terminal runs, as the system sees them: the name of the one in front, and the local ports its
//! programs listen on (the pane bar's `:8080`). Asked only for the terminal on screen, every few seconds.

/// A process's name: `java`.
pub fn name(pid: u32) -> String {
    #[cfg(windows)]
    if let Some((.., name)) = all().into_iter().find(|p| p.0 == pid) {
        return name;
    }
    #[cfg(target_os = "macos")]
    if let Ok(name) = libproc::libproc::proc_pid::name(pid as i32)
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
                    program: name(pid),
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

/// Every process: its id, its parent's, its name without `.exe`. A parent that ended may have left its id to another:
/// a shell's own children are still right, as the shell runs.
#[cfg(windows)]
fn all() -> Vec<(u32, u32, String)> {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
    // SAFETY: the snapshot is ours until closed, and each entry is a struct of ours with its size said.
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry) != 0;
        while more {
            let end = entry.szExeFile.iter().position(|c| *c == 0);
            let name = &entry.szExeFile[..end.unwrap_or(entry.szExeFile.len())];
            let name = String::from_utf16_lossy(name);
            out.push((
                entry.th32ProcessID,
                entry.th32ParentProcessID,
                crate::shell::plain(&name).to_owned(),
            ));
            more = Process32NextW(snapshot, &mut entry) != 0;
        }
        CloseHandle(snapshot);
    }
    out
}

/// The program `shell` runs itself, when it runs one.
#[cfg(windows)]
pub fn child(shell: u32) -> Option<u32> {
    (all().iter())
        .find(|(_, parent, name)| *parent == shell && name != "conhost")
        .map(|p| p.0)
}

#[cfg(windows)]
fn descendants(root: u32) -> Vec<u32> {
    below(
        root,
        &all().into_iter().map(|p| (p.0, p.1)).collect::<Vec<_>>(),
    )
}

#[cfg(all(unix, not(target_os = "macos")))]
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
    below(root, &all)
}

/// The processes of `all` (an id and its parent's) under `root`, a few levels down.
#[cfg(not(target_os = "macos"))]
fn below(root: u32, all: &[(u32, u32)]) -> Vec<u32> {
    let mut out = Vec::new();
    let mut level = vec![root];
    for _ in 0..6 {
        let next: Vec<u32> = all
            .iter()
            .filter(|(p, pp)| level.contains(pp) && *p != *pp && !out.contains(p))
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

#[cfg(windows)]
fn listening(pid: u32) -> Vec<u16> {
    use windows_sys::Win32::NetworkManagement::IpHelper::{
        GetExtendedTcpTable, MIB_TCP6ROW_OWNER_PID, MIB_TCPROW_OWNER_PID,
        TCP_TABLE_OWNER_PID_LISTENER,
    };
    use windows_sys::Win32::Networking::WinSock::{AF_INET, AF_INET6};
    /// The listeners' rows of one family: a count, then the rows.
    fn rows<Row: Copy>(family: u16) -> Vec<Row> {
        let mut size = 0u32;
        // Grown between the two calls, it is asked for again.
        for _ in 0..4 {
            let mut table = vec![0u32; (size as usize).div_ceil(4)];
            // SAFETY: the table is ours and `size` bytes long; a null one only asks for the size.
            let refused = unsafe {
                GetExtendedTcpTable(
                    match size {
                        0 => std::ptr::null_mut(),
                        _ => table.as_mut_ptr().cast(),
                    },
                    &mut size,
                    0,
                    family as u32,
                    TCP_TABLE_OWNER_PID_LISTENER,
                    0,
                )
            };
            if refused == 0 && !table.is_empty() {
                let most = (table.len() - 1) * 4 / size_of::<Row>();
                let count = (table[0] as usize).min(most);
                // SAFETY: a row is made of u32s alone and `count` of them fit after the table's first word.
                return unsafe {
                    std::slice::from_raw_parts(table.as_ptr().add(1).cast::<Row>(), count)
                }
                .to_vec();
            }
        }
        Vec::new()
    }
    // The port is in the low half, in the network's order.
    let port = |p: u32| u16::from_be(p as u16);
    let mut ports: Vec<u16> = rows::<MIB_TCPROW_OWNER_PID>(AF_INET)
        .iter()
        .filter(|r| r.dwOwningPid == pid)
        .map(|r| port(r.dwLocalPort))
        .collect();
    for row in rows::<MIB_TCP6ROW_OWNER_PID>(AF_INET6) {
        let port = port(row.dwLocalPort);
        if row.dwOwningPid == pid && !ports.contains(&port) {
            ports.push(port);
        }
    }
    ports
}

#[cfg(all(unix, not(target_os = "macos")))]
fn listening(_pid: u32) -> Vec<u16> {
    Vec::new()
}

#[cfg(all(test, any(target_os = "macos", windows)))]
mod tests {
    use super::*;

    #[test]
    fn a_child_listening_is_found_under_its_parent() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        assert!(listening(std::process::id()).contains(&port));
        assert!(!name(std::process::id()).is_empty());
        #[cfg(windows)]
        {
            let parent = all().into_iter().find(|p| p.0 == std::process::id());
            assert!(descendants(parent.unwrap().1).contains(&std::process::id()));
        }
    }
}
