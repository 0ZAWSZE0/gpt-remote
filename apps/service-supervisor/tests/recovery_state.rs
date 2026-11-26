use service_supervisor::recovery::{RecoveryDecision, RecoveryPolicy};
use std::time::Duration;

fn policy() -> RecoveryPolicy {
    RecoveryPolicy::new(
        [
            Duration::from_secs(5),
            Duration::from_secs(15),
            Duration::from_secs(30),
        ],
        Duration::from_secs(10 * 60),
        Duration::from_secs(10 * 60),
    )
}

#[test]
fn recovery_uses_five_fifteen_and_thirty_seconds_then_exhausts_its_window() {
    let policy = policy();
    let now = 1_000_000;
    assert_eq!(
        policy.decide(now, &[]),
        RecoveryDecision::Attempt {
            attempt: 1,
            delay: Duration::from_secs(5)
        }
    );
    assert_eq!(
        policy.decide(now, &[now - 1_000]),
        RecoveryDecision::Attempt {
            attempt: 2,
            delay: Duration::from_secs(15)
        }
    );
    assert_eq!(
        policy.decide(now, &[now - 1_000, now - 500]),
        RecoveryDecision::Attempt {
            attempt: 3,
            delay: Duration::from_secs(30)
        }
    );
    assert_eq!(
        policy.decide(now, &[now - 1_000, now - 500, now - 100]),
        RecoveryDecision::Exhausted
    );
}

#[test]
fn attempts_outside_the_rolling_ten_minute_window_are_ignored() {
    let policy = policy();
    let now = 2_000_000;
    let old = now - 700_000;
    assert_eq!(
        policy.decide(now, &[old, old + 100, old + 200]),
        RecoveryDecision::Attempt {
            attempt: 1,
            delay: Duration::from_secs(5)
        }
    );
}

#[test]
fn ten_minutes_of_continuous_health_is_required_to_reset_the_window() {
    let policy = policy();
    assert!(!policy.health_reset_due(10_000, 609_999));
    assert!(!policy.health_reset_due(10_000, 610_000 - 1));
    assert!(policy.health_reset_due(10_000, 610_000));
}
