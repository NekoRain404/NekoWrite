// Classic BPF seccomp deny-list adapted from the NKO-120 LOK hardening probe.
// x86_64 only; bwrap installs this before exec. Unknown syscalls are allowed,
// so this is a defence-in-depth deny-list, not a default-deny policy.

pub const SECCOMP_RET_ALLOW: u32 = 0x7fff_0000;
pub const SECCOMP_RET_ERRNO: u32 = 0x0005_0000;
pub const SECCOMP_RET_KILL_PROCESS: u32 = 0x8000_0000;
pub const AUDIT_ARCH_X86_64: u32 = 0xc000_003e;
pub const EPERM: u32 = 1;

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

/// Build the raw classic-BPF program consumed by `bwrap --seccomp FD`.
pub fn build_bpf() -> Vec<u8> {
    let mut ins = Vec::new();
    // Reject non-x86_64 ABIs outright so 32-bit syscall numbers cannot bypass.
    ins.push(bpf_ld(4)); // seccomp_data.arch
    ins.push(bpf_jeq(AUDIT_ARCH_X86_64, 1, 0));
    ins.push(bpf_ret(SECCOMP_RET_KILL_PROCESS));
    ins.push(bpf_ld(0)); // seccomp_data.nr

    // Escape/privilege syscalls the fixed Tectonic worker has no legitimate
    // use for. Tectonic is static and single-process; it never mounts, ptrace,
    // load modules, alter clocks, or join namespaces.
    let deny = [
        101u32, // ptrace
        103,    // syslog
        155,    // pivot_root
        159,    // adjtimex
        161,    // chroot
        163,    // acct
        164,    // settimeofday
        165,    // mount
        166,    // umount2
        167,    // swapon
        168,    // swapoff
        169,    // reboot
        170,    // sethostname
        171,    // setdomainname
        172,    // iopl
        173,    // ioperm
        175,    // init_module
        176,    // delete_module
        227,    // clock_settime
        246,    // kexec_load
        248,    // add_key
        249,    // request_key
        250,    // keyctl
        272,    // unshare
        298,    // perf_event_open
        304,    // open_by_handle_at
        305,    // clock_adjtime
        308,    // setns
        310,    // process_vm_readv
        311,    // process_vm_writev
        313,    // finit_module
        320,    // kexec_file_load
        321,    // bpf
        323,    // userfaultfd
    ];
    for nr in deny {
        ins.push(bpf_jeq(nr, 0, 1));
        ins.push(bpf_ret(SECCOMP_RET_ERRNO | EPERM));
    }

    // Allow only AF_UNIX sockets. Tectonic with a local bundle must not need
    // AF_INET/AF_INET6; the network namespace already isolates routing.
    ins.push(bpf_jeq(41, 0, 3)); // socket
    ins.push(bpf_ld(16)); // args[0] low 32 bits
    ins.push(bpf_jeq(1 /* AF_UNIX */, 1, 0));
    ins.push(bpf_ret(SECCOMP_RET_ERRNO | EPERM));

    ins.push(bpf_ret(SECCOMP_RET_ALLOW));

    let mut bytes = Vec::with_capacity(ins.len() * 8);
    for insn in ins {
        bytes.extend_from_slice(&insn.code.to_le_bytes());
        bytes.push(insn.jt);
        bytes.push(insn.jf);
        bytes.extend_from_slice(&insn.k.to_le_bytes());
    }
    bytes
}
