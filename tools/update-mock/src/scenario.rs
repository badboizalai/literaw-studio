use std::time::Duration;

macro_rules! scenarios {
    ($($variant:ident => $id:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, Eq, PartialEq)]
        pub(crate) enum Scenario { $($variant),+ }

        impl Scenario {
            pub(crate) const IDS: &[&str] = &[$($id),+];

            pub(crate) fn id(self) -> &'static str {
                match self { $(Self::$variant => $id),+ }
            }
        }

        impl std::str::FromStr for Scenario {
            type Err = anyhow::Error;

            fn from_str(id: &str) -> anyhow::Result<Self> {
                match id {
                    $($id => Ok(Self::$variant),)+
                    _ => anyhow::bail!("unknown scenario: {id}"),
                }
            }
        }
    };
}

scenarios! {
    Valid => "valid",
    None => "none",
    BadSignature => "bad-signature",
    TamperedBody => "tampered-body",
    UnknownKey => "unknown-key",
    NextKey => "next-key",
    NoAuthenticode => "no-authenticode",
    ForeignUrl => "foreign-url",
    BadSchema => "bad-schema",
    Oversize => "oversize",
    Cut40 => "cut-40",
    CutAlways => "cut-always",
    Http500 => "http-500",
    Timeout15s => "timeout-15s",
    DnsFail => "dns-fail",
    Downgrade => "downgrade",
    Major2 => "major-2",
    ChannelSplit => "channel-split",
    Rollout10 => "rollout-10",
    RecordOnly => "record-only",
    ValidSlow => "valid-slow",
    Portable => "portable",
    KillSwitch => "kill-switch",
    InstallerFails => "installer-fails",
    RollbackOffline => "rollback-offline",
}

impl Scenario {
    pub(crate) fn delay(self, download: bool) -> Duration {
        Duration::from_secs(match (self, download) {
            (Self::Timeout15s, false) => 15,
            (Self::ValidSlow, true) => 60,
            _ => 0,
        })
    }
}
