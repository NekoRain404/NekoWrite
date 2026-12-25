//! Test entry for `rustc --test policy.rs`; every module is explicitly wired.

#[path = "tests/lifecycle.rs"]
mod lifecycle;
#[path = "tests/network_resources.rs"]
mod network_resources;
#[path = "tests/profile_runtime.rs"]
mod profile_runtime;
#[path = "tests/security_probe.rs"]
mod security_probe;
#[path = "tests/support.rs"]
mod support;

macro_rules! worker_tests {
    ($name:ident, $profile:expr) => {
        mod $name {
            #[test]
            fn probe() {
                super::profile_runtime::probe($profile);
            }

            #[test]
            fn security() {
                super::security_probe::security($profile);
            }

            #[test]
            fn network() {
                super::network_resources::network($profile);
            }

            #[test]
            fn limits() {
                super::network_resources::limits($profile);
            }

            #[test]
            fn grant() {
                super::lifecycle::grant($profile);
            }

            #[test]
            fn revoke_ttl() {
                super::lifecycle::revoke_ttl($profile);
            }

            #[test]
            fn cancel_tree() {
                super::lifecycle::cancel_tree($profile);
            }

            #[test]
            fn timeout_exit() {
                super::lifecycle::timeout_exit($profile);
            }

            #[test]
            fn stale_kill_failure() {
                super::lifecycle::stale_kill_failure($profile);
            }

            #[test]
            fn claim_safety() {
                super::security_probe::claim_safety($profile);
            }

            #[test]
            fn parallel_late() {
                super::lifecycle::parallel_late($profile);
            }
        }
    };
}

worker_tests!(tex_worker, crate::profile::Profile::TEX_WORKER);
worker_tests!(agent_cli, crate::profile::Profile::AGENT_CLI);

mod lok_worker {
    #[test]
    fn probe() {
        super::profile_runtime::probe(crate::profile::Profile::LOK_WORKER);
    }

    #[test]
    fn security() {
        super::security_probe::security(crate::profile::Profile::LOK_WORKER);
    }

    #[test]
    fn network() {
        super::network_resources::network(crate::profile::Profile::LOK_WORKER);
    }

    #[test]
    fn limits() {
        super::network_resources::limits(crate::profile::Profile::LOK_WORKER);
    }

    #[test]
    fn grant() {
        super::lifecycle::grant(crate::profile::Profile::LOK_WORKER);
    }

    #[test]
    fn revoke_ttl() {
        super::lifecycle::revoke_ttl(crate::profile::Profile::LOK_WORKER);
    }

    #[test]
    fn cancel_tree() {
        super::lifecycle::cancel_tree(crate::profile::Profile::LOK_WORKER);
    }

    #[test]
    fn timeout_exit() {
        super::lifecycle::timeout_exit(crate::profile::Profile::LOK_WORKER);
    }

    #[test]
    fn stale_kill_failure() {
        super::lifecycle::stale_kill_failure(crate::profile::Profile::LOK_WORKER);
    }

    #[test]
    fn claim_safety() {
        super::security_probe::claim_safety(crate::profile::Profile::LOK_WORKER);
    }

    #[test]
    fn parallel_late() {
        super::lifecycle::parallel_late(crate::profile::Profile::LOK_WORKER);
    }

    #[test]
    fn decode_probe() {
        super::profile_runtime::decode_probe(crate::profile::Profile::LOK_WORKER);
    }
}

#[test]
fn inherited_fd_closed() {
    security_probe::inherited_fd_closed();
}

#[test]
fn command_argv_contract() {
    profile_runtime::argv_contract();
}

#[test]
fn userns_fixture_probe() {
    security_probe::userns_probe();
}
