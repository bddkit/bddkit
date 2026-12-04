use super::*;

/// A file that lives in memory: the stream is read back from here, and no
/// test leaves anything in the temporary directory.
#[derive(Clone, Default)]
struct Sink(Arc<Mutex<Vec<u8>>>);

impl Sink {
    fn bytes(&self) -> Vec<u8> {
        self.0.lock().expect("sink").clone()
    }

    fn lines(&self) -> Vec<Value> {
        String::from_utf8(self.bytes())
            .expect("UTF-8")
            .lines()
            .map(|line| serde_json::from_str(line).expect("every line is one JSON object"))
            .collect()
    }
}

impl Write for Sink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().expect("sink").extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn the_null_sentinel_is_written_as_the_null_slot_wherever_it_nests() {
    let sink = Sink::default();
    let events = Events::start(sink.clone());
    events.emit(
        "step_finished",
        json!({"warnings": [format!("x = {NULL_SENTINEL}")], "failure": NULL_SENTINEL}),
    );
    events.finish(json!({"exit": 0})).expect("finish");

    let raw = String::from_utf8(sink.bytes()).expect("UTF-8");
    assert!(!raw.contains("\\u0000") && !raw.contains('\0'), "{raw}");
    let first = &sink.lines()[0];
    assert_eq!(first["failure"], "<<null>>");
    assert_eq!(first["warnings"][0], "x = <<null>>");
}

/// Four threads emit a fixed number of events; all of them meet at a
/// barrier, and the terminator is written while they carry on. Whatever
/// they send after it must neither panic, nor wait, nor reach the sink.
#[test]
fn nothing_follows_the_terminator_whatever_is_still_emitting() {
    let sink = Sink::default();
    let events = Events::start(sink.clone());
    let barrier = Arc::new(std::sync::Barrier::new(5));
    let spammers: Vec<_> = (0..4)
        .map(|_| {
            let (events, barrier) = (events.clone(), Arc::clone(&barrier));
            std::thread::spawn(move || {
                for _ in 0..2_000 {
                    events.emit("step_started", json!({"text": "x"}));
                }
                barrier.wait();
                for _ in 0..2_000 {
                    events.emit("step_started", json!({"text": "x"}));
                }
            })
        })
        .collect();
    barrier.wait();
    events
        .finish(json!({"exit": 130, "signal": "SIGINT"}))
        .expect("finish");
    let written = sink.bytes().len();
    for spammer in spammers {
        spammer.join().expect("an emit site never panics");
    }

    let lines = sink.lines();
    let last = lines.last().expect("lines");
    assert_eq!(last["type"], "run_finished");
    assert_eq!(last["signal"], "SIGINT");
    assert_eq!(
        lines.iter().filter(|l| l["type"] == "run_finished").count(),
        1
    );
    assert_eq!(
        sink.bytes().len(),
        written,
        "something was written after it"
    );
}

/// A producer that never lets the queue run dry must not keep the writer
/// from writing: with everything queued up front, the old loop made ONE write.
#[test]
fn a_backlog_is_written_in_bounded_batches() {
    struct Writes(Arc<Mutex<Vec<usize>>>);
    impl Write for Writes {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0.lock().expect("sizes").push(bytes.len());
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let (tx, rx) = channel();
    let line = json!({"type": "step_started", "t": 0, "text": "x".repeat(100)});
    for _ in 0..5_000 {
        tx.send(line.clone()).expect("queue");
    }
    tx.send(json!({"type": TERMINATOR, "t": 0})).expect("queue");
    let sizes = Arc::new(Mutex::new(Vec::new()));

    write_loop(Writes(Arc::clone(&sizes)), &rx).expect("write");

    let sizes = sizes.lock().expect("sizes");
    assert!(sizes.len() > 5, "{} writes for ~700 KB", sizes.len());
    assert!(
        sizes.iter().all(|size| *size < BATCH_LIMIT + 1_024),
        "{sizes:?}"
    );
}

/// A world whose trace writes into a fresh sink, with one step in flight:
/// what the three `debug` steps meet. `events.finish` closes the stream, and
/// the sink's lines are then `step_started` and whatever the step recorded.
fn showing(redactor: Redactor) -> (crate::world::World, Sink, Events) {
    let sink = Sink::default();
    let events = Events::start(sink.clone());
    let mut world = crate::world::World::new(
        Arc::new(crate::unique::Generator::new()),
        None,
        crate::options::Options::default(),
        Artifacts::for_test(),
    );
    world.trace = Trace {
        events: Some(events.clone()),
        file: "a.feature".into(),
        ..Trace::off()
    };
    world.set_redactor(redactor);
    world.trace.step_started(
        "Given ",
        "s",
        Origin {
            line: 3,
            index: None,
            comment: None,
        },
        Path::new("a.feature"),
        Vec::new(),
        None,
    );
    (world, sink, events)
}

/// The `evidence` line of a stream that holds exactly one.
fn only_evidence(sink: &Sink) -> Value {
    let lines = sink.lines();
    let found: Vec<_> = lines
        .iter()
        .filter(|line| line["type"] == "evidence")
        .collect();
    assert_eq!(found.len(), 1, "{lines:?}");
    found[0].clone()
}

#[test]
fn show_all_variables_records_every_line_it_printed_as_evidence_of_its_step() {
    let (mut world, sink, events) = showing(Redactor::disabled());
    world.vars.set("order", "ord-7f3a91".to_string());
    crate::steps::debug::show_all_variables(&world).expect("prints");
    events.finish(json!({"exit": 0})).expect("finish");

    let evidence = only_evidence(&sink);
    assert_eq!(evidence["file"], "a.feature");
    assert_eq!(evidence["scenario"], 0);
    assert_eq!(evidence["step"], 0, "the step in flight");
    assert_eq!(evidence["group"], "debug");
    assert_eq!(evidence["kind"], "text");
    assert_eq!(
        evidence["content"],
        "=== All variables ===\norder: ord-7f3a91"
    );
    assert!(
        evidence.get("resource").is_none(),
        "the host has no instance"
    );
}

#[test]
fn show_variable_records_the_line_it_printed_as_evidence_of_its_step() {
    let (mut world, sink, events) = showing(Redactor::disabled());
    world.vars.set("order", "ord-7f3a91".to_string());
    crate::steps::debug::show_variable(&world, "order").expect("prints");
    events.finish(json!({"exit": 0})).expect("finish");

    let evidence = only_evidence(&sink);
    assert_eq!(evidence["step"], 0);
    assert_eq!(evidence["kind"], "text");
    assert_eq!(evidence["content"], "order: ord-7f3a91");
}

#[test]
fn print_table_records_the_grid_it_printed_as_evidence_of_its_step() {
    let (world, sink, events) = showing(Redactor::disabled());
    let table = vec![
        vec!["order".to_string(), "status".to_string()],
        vec!["ord-1".to_string(), "paid".to_string()],
    ];
    crate::steps::debug::print_table(&world, Some(&table)).expect("prints");
    events.finish(json!({"exit": 0})).expect("finish");

    let evidence = only_evidence(&sink);
    assert_eq!(evidence["step"], 0);
    assert_eq!(evidence["kind"], "text");
    assert_eq!(
        evidence["content"],
        "| order | status |\n| ord-1 | paid   |"
    );
}

/// The exception of section 9.1: these three steps are a tester asking to be
/// shown a value, so they record without `--evidence` — and nothing else does.
#[test]
fn a_debug_step_records_with_no_evidence_source_and_no_other_evidence_does() {
    let (mut world, sink, events) = showing(Redactor::disabled());
    assert!(!world.trace.evidence_on(), "no source is active");
    world.vars.set("order", "ord-7f3a91".to_string());
    crate::steps::debug::show_variable(&world, "order").expect("prints");
    world.trace.attempt(1, "not yet");
    let statement = json!({"sql": "select 1", "binds": [], "duration_us": 0});
    let statement = SqlDiagnostic::from_plugin(&statement, "main").expect("its shape");
    world.trace.sql_in("db", &statement, None);
    events.finish(json!({"exit": 0})).expect("finish");

    let kinds: Vec<_> = sink
        .lines()
        .iter()
        .map(|line| line["type"].as_str().expect("type").to_owned())
        .collect();
    assert_eq!(kinds, ["step_started", "evidence", "run_finished"]);
}

#[test]
fn a_debug_step_records_nothing_without_a_stream() {
    let (mut world, sink, events) = showing(Redactor::disabled());
    world.trace = Trace::off();
    world.vars.set("order", "ord-7f3a91".to_string());
    crate::steps::debug::show_all_variables(&world).expect("prints");
    events.finish(json!({"exit": 0})).expect("finish");

    let kinds: Vec<_> = sink
        .lines()
        .iter()
        .map(|line| line["type"].as_str().expect("type").to_owned())
        .collect();
    assert_eq!(kinds, ["step_started", "run_finished"]);
}

/// The size rule of section 9.3: long text is a file under the artifact root,
/// referenced at the top level of the event, never a 16 KiB line in the stream.
#[test]
fn text_over_the_inline_limit_is_written_to_a_file_and_referenced() {
    let dir = std::env::temp_dir().join(format!("bddkit-printed-{}", std::process::id()));
    let (mut world, sink, events) = showing(Redactor::disabled());
    world.artifacts = Arc::new(Artifacts::new(Some(dir.clone()), "r1").expect("resolves"));
    world.vars.set("long", "x".repeat(INLINE_LIMIT));
    crate::steps::debug::show_variable(&world, "long").expect("prints");
    events.finish(json!({"exit": 0})).expect("finish");

    let evidence = only_evidence(&sink);
    assert!(evidence.get("content").is_none(), "{evidence}");
    assert_eq!(evidence["media_type"], "text/plain");
    let size = "long: ".len() + INLINE_LIMIT;
    assert_eq!(evidence["size"], size);
    let path = evidence["path"].as_str().expect("a root-relative path");
    let written = std::fs::read_to_string(dir.join(path)).expect("the file is complete");
    std::fs::remove_dir_all(&dir).expect("cleans up after itself");
    assert_eq!(written.len(), size);
}

#[test]
fn a_sensitive_value_is_masked_in_the_event_as_it_is_on_stderr() {
    let redactor = Redactor::new(
        &crate::privacy::Privacy::default(),
        crate::privacy::Secrets::new(crate::privacy::DEFAULT_MIN_LENGTH),
    );
    let (mut world, sink, events) = showing(redactor);
    world
        .vars
        .set("secret_pin", "pin-secret-value-1".to_string());
    crate::steps::debug::show_all_variables(&world).expect("prints");
    events.finish(json!({"exit": 0})).expect("finish");

    let content = only_evidence(&sink)["content"]
        .as_str()
        .expect("text")
        .to_owned();
    assert_eq!(content, "=== All variables ===\nsecret_pin: ***");
}

/// One failed scenario whose step ran a statement, its evidence deferred;
/// the types of the lines written once the scenario finished.
fn deferred_scenario(interrupted: bool) -> Vec<Value> {
    let sink = Sink::default();
    let events = Events::start(sink.clone());
    let mut trace = Trace {
        events: Some(events.clone()),
        file: "a.feature".into(),
        ..Trace::off()
    };
    let sources = Sources::parse("failures").expect("parses");
    trace.collect_evidence(Artifacts::for_test(), sources, 0);
    let origin = Origin {
        line: 3,
        index: None,
        comment: None,
    };
    trace.step_started(
        "Given ",
        "s",
        origin,
        Path::new("a.feature"),
        Vec::new(),
        None,
    );
    assert!(trace.evidence_on(), "a plugin is told evidence is wanted");
    let statement = json!({"sql": "select 1", "binds": [], "duration_us": 0});
    let statement = SqlDiagnostic::from_plugin(&statement, "main").expect("its shape");
    trace.sql_in("db", &statement, None);
    trace.step_finished(Some(FailureKind::Assertion), Duration::ZERO, &[]);
    let failure = Some(("boom", FailureKind::Assertion));
    trace.scenario_finished(failure, Duration::ZERO, interrupted);
    events.finish(json!({"exit": 1})).expect("finish");
    sink.lines()
}

#[test]
fn a_scenario_that_fails_after_an_interrupt_drops_its_deferred_evidence() {
    let kinds = |lines: Vec<Value>| -> Vec<String> {
        lines
            .iter()
            .map(|line| line["type"].as_str().expect("type").to_owned())
            .collect()
    };
    assert_eq!(
        kinds(deferred_scenario(false)),
        [
            "step_started",
            "step_finished",
            "evidence",
            "scenario_finished",
            "run_finished"
        ]
    );
    // A plugin instance dropped by the interrupt's shutdown fails the step:
    // that scenario was stopped, not failed.
    let lines = deferred_scenario(true);
    assert_eq!(
        kinds(lines.clone()),
        [
            "step_started",
            "step_finished",
            "scenario_finished",
            "run_finished"
        ]
    );
    assert_eq!(lines[2]["evidence"], "none");
}

#[test]
fn sources_are_named_once_in_canonical_order_and_an_unknown_one_is_refused() {
    let sources = Sources::parse("all, failures,marked,all").expect("parses");
    assert_eq!(sources.names(), ["marked", "failures", "all"]);
    assert!(!Sources::default().any());
    let error = Sources::parse("marked,").expect_err("an empty name");
    assert!(
        error.contains("expected marked, failures or all"),
        "{error}"
    );
    let from_yaml: Sources = serde_yaml_ng::from_str("[failures]").expect("a list");
    assert_eq!(from_yaml.names(), ["failures"]);
    assert!(serde_yaml_ng::from_str::<Sources>("[nope]").is_err());
}

#[test]
fn a_failed_write_is_kept_and_the_emit_sites_never_notice() {
    struct Broken;
    impl Write for Broken {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::other("no space left"))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let events = Events::start(Broken);
    for _ in 0..100 {
        events.emit("step_started", json!({}));
    }
    let error = events.finish(json!({"exit": 0})).expect_err("kept");
    assert!(error.to_string().contains("no space left"), "{error}");
}
