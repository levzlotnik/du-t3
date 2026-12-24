//! Integration tests for Tier-2 Eval B7 (`b7_typestate`).

du_t3::setup!();
use du_t3::std::TBool;
use du_t3_eval_b7_typestate::{Store, TxMode};

#[test]
fn mode_macro_and_can_write_algebra() {
    type Ro = TxMode::mode!(ro);
    type Rw = TxMode::mode!(rw);
    assert_defeq::<TxMode::CanWrite<Ro>, TBool::False>();
    assert_defeq::<TxMode::CanWrite<Rw>, TBool::True>();
}

#[test]
fn rw_savepoint_rollback_release_and_commit() {
    let mut store = Store::new();

    {
        let mut tx = store.begin_rw();
        tx.set("alpha", "1");
        let mut sp = tx.savepoint();
        sp.set("alpha", "2");
        sp.set("beta", "temp");
        assert_eq!(sp.get("alpha"), Some("2"));
        let mut tx = sp.rollback_savepoint();
        assert_eq!(tx.get("alpha"), Some("1"));
        assert_eq!(tx.get("beta"), None);

        let mut sp2 = tx.savepoint();
        sp2.set("gamma", "kept");
        let tx = sp2.release_savepoint();
        tx.commit();
    }

    assert_eq!(store.get_committed("alpha"), Some("1"));
    assert_eq!(store.get_committed("beta"), None);
    assert_eq!(store.get_committed("gamma"), Some("kept"));

    {
        let mut ro = store.begin_ro();
        assert_eq!(ro.get("gamma"), Some("kept"));
        ro.commit();
    }

    let summaries: Vec<String> = store.audit_log().iter().map(|e| e.summary()).collect();
    assert!(summaries.iter().any(|s| s == "[WRITE] alpha=1"));
    assert!(summaries.iter().any(|s| s == "[SAVEPOINT] rollback"));
    assert!(summaries.iter().any(|s| s == "[READ] gamma"));
}
