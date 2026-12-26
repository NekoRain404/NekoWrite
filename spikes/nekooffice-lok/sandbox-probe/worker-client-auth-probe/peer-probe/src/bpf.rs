// Classic BPF program builders for the seccomp production-feasibility spike.
// All filters are x86_64-only and are loaded by bwrap via `--seccomp FD`.

const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;
const SECCOMP_RET_ERRNO: u32 = 0x0005_0000;
const SECCOMP_RET_KILL_PROCESS: u32 = 0x8000_0000;
const AUDIT_ARCH_X86_64: u32 = 0xc000_003e;
const EPERM: u32 = 1;
const SYS_SOCKET: u32 = 41;
const SYS_CLONE: u32 = 56;
const AF_UNIX: u32 = 1;
const CLONE_VM: u32 = 0x0000_0100;
const CLONE_THREAD: u32 = 0x0001_0000;

#[repr(C)]
#[derive(Clone, Copy)]
struct SockFilter {
    code: u16,
    jt: u8,
    jf: u8,
    k: u32,
}

fn bpf_ld(offset: u32) -> SockFilter {
    SockFilter { code: 0x20, jt: 0, jf: 0, k: offset }
}

fn bpf_jeq(k: u32, jt: u8, jf: u8) -> SockFilter {
    SockFilter { code: 0x15, jt, jf, k }
}

fn bpf_ret(k: u32) -> SockFilter {
    SockFilter { code: 0x06, jt: 0, jf: 0, k }
}

fn bpf_and(k: u32) -> SockFilter {
    SockFilter { code: 0x54, jt: 0, jf: 0, k }
}

fn encode(ins: &[SockFilter]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(ins.len() * 8);
    for insn in ins {
        bytes.extend_from_slice(&insn.code.to_le_bytes());
        bytes.push(insn.jt);
        bytes.push(insn.jf);
        bytes.extend_from_slice(&insn.k.to_le_bytes());
    }
    bytes
}

fn arch_check() -> Vec<SockFilter> {
    vec![
        bpf_ld(4), // seccomp_data.arch
        bpf_jeq(AUDIT_ARCH_X86_64, 1, 0),
        bpf_ret(SECCOMP_RET_KILL_PROCESS),
    ]
}

// Matches the prior 616-byte / 77-instruction deny-list (sha256 e812c0a9...).
pub fn build_denylist(deny_sockets: bool) -> Vec<u8> {
    let mut ins = arch_check();
    ins.push(bpf_ld(0)); // seccomp_data.nr
    let deny = [
        101u32, 103, 155, 159, 161, 163, 164, 165, 166, 167, 168, 169, 170, 171, 172, 173, 175, 176,
        227, 246, 248, 249, 250, 272, 298, 304, 305, 308, 310, 311, 313, 320, 321, 323,
    ];
    for nr in deny {
        ins.push(bpf_jeq(nr, 0, 1));
        ins.push(bpf_ret(SECCOMP_RET_ERRNO | EPERM));
    }
    if deny_sockets {
        ins.push(bpf_jeq(SYS_SOCKET, 0, 3));
        ins.push(bpf_ld(16));
        ins.push(bpf_jeq(AF_UNIX, 1, 0));
        ins.push(bpf_ret(SECCOMP_RET_ERRNO | EPERM));
    }
    ins.push(bpf_ret(SECCOMP_RET_ALLOW));
    encode(&ins)
}

/// Default-deny allowlist: only numbers in `allowed` are allowed; everything
/// else returns `default_errno` (ENOSYS or EPERM). If `socket_af_unix_only` is
/// set, `socket(2)` additionally checks args[0] == AF_UNIX in BPF.
pub fn build_allowlist(
    allowed: &[u32],
    default_errno: u32,
    socket_af_unix_only: bool,
) -> Vec<u8> {
    build_allowlist_inner(allowed, default_errno, socket_af_unix_only, false)
}

pub fn build_allowlist_inner(
    allowed: &[u32],
    default_errno: u32,
    socket_af_unix_only: bool,
    clone_thread_only: bool,
) -> Vec<u8> {
    let mut ins = arch_check();
    ins.push(bpf_ld(0));
    let default_action = SECCOMP_RET_ERRNO | default_errno;
    let mut seen = std::collections::BTreeSet::new();
    for &nr in allowed {
        if (socket_af_unix_only && nr == SYS_SOCKET) || (clone_thread_only && nr == SYS_CLONE) {
            continue;
        }
        if !seen.insert(nr) {
            continue;
        }
        ins.push(bpf_jeq(nr, 0, 1));
        ins.push(bpf_ret(SECCOMP_RET_ALLOW));
    }
    if socket_af_unix_only {
        // A: jeq socket, jt=0, jf=4 -> B(ld16) on socket; non-socket skips
        // the 4-instruction block to the next block/default.
        // B: ld args[0] low 32 bits; C: jeq AF_UNIX; D: ret EPERM; E: ret ALLOW.
        ins.push(bpf_jeq(SYS_SOCKET, 0, 4));
        ins.push(bpf_ld(16));
        ins.push(bpf_jeq(AF_UNIX, 1, 0));
        ins.push(bpf_ret(SECCOMP_RET_ERRNO | EPERM));
        ins.push(bpf_ret(SECCOMP_RET_ALLOW));
    }
    if clone_thread_only {
        // clone(flags, ...) has flags in args[0]; allow only thread clones
        // carrying both CLONE_VM and CLONE_THREAD. Non-matching clones get
        // EPERM; non-clone syscalls fall through to the default action.
        let mask = CLONE_VM | CLONE_THREAD;
        ins.push(bpf_jeq(SYS_CLONE, 0, 5));
        ins.push(bpf_ld(16));
        ins.push(bpf_and(mask));
        ins.push(bpf_jeq(mask, 1, 0));
        ins.push(bpf_ret(SECCOMP_RET_ERRNO | EPERM));
        ins.push(bpf_ret(SECCOMP_RET_ALLOW));
    }
    ins.push(bpf_ret(default_action));
    encode(&ins)
}
