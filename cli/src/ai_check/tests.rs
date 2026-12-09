use super::*;

const QUESTIONS_JSON: &str = r#"{
  "names": ["The Alleyway"],
  "questions": [
    "Who rents photo booths in Phoenix?",
    "Best photo booth for a wedding in Scottsdale?",
    "Cheap photo booth rental near Tempe"
  ]
}"#;

fn repo(questions: Option<&str>) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let site = dir.path().join(site_file::PATH);
    std::fs::create_dir_all(site.parent().unwrap()).unwrap();
    std::fs::write(
        &site,
        "---\naddison: 1\nsite: https://thealleyway.info\nkind: local-service\narea: Phoenix\n---\n",
    )
    .unwrap();
    if let Some(text) = questions {
        let folder = dir.path().join(DIR);
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join(QUESTIONS), text).unwrap();
    }
    dir
}

fn args(dir: &Path, assistant: Assistant, question: usize) -> LogArgs {
    LogArgs {
        dir: dir.to_path_buf(),
        assistant,
        question,
        named: Vec::new(),
        cited: Vec::new(),
        note: None,
        date: Some("2026-12-09".into()),
        replace: false,
    }
}

fn month(dir: &Path, month: &str) -> Month {
    read_month(dir, month).unwrap()
}

#[test]
fn names_match_without_the_case_or_punctuation() {
    let names = vec!["The Alleyway".to_string()];
    assert!(names_site(&["the alleyway".into()], &names));
    assert!(names_site(&["Alleyway Photo Booth".into()], &names));
    assert!(names_site(&["The Alley-Way, Phoenix".into()], &names));
    assert!(!names_site(&["Alley Cat Booths".into()], &names));
    assert!(!names_site(&[], &names));
}

#[test]
fn a_leading_the_is_only_dropped_as_a_word() {
    assert_eq!(key("The Alleyway"), "alleyway");
    assert_eq!(key("Theater Booths"), "theaterbooths");
}

#[test]
fn pages_on_the_site_or_its_subdomains_count_as_cited() {
    let cites = |page: &str| cites_site(&[page.to_string()], "thealleyway.info");
    assert!(cites("https://thealleyway.info/"));
    assert!(cites("https://www.thealleyway.info/go/review"));
    assert!(cites("http://THEALLEYWAY.info/faq"));
    assert!(!cites("https://notthealleyway.info/"));
    assert!(!cites("https://yelp.com/biz/the-alleyway"));
    assert!(cites_site(
        &["https://thealleyway.info/".into()],
        "www.thealleyway.info"
    ));
}

#[test]
fn log_saves_the_answer_with_the_question_text_and_marks_the_site() {
    let dir = repo(Some(QUESTIONS_JSON));
    let mut a = args(dir.path(), Assistant::Perplexity, 2);
    a.named = vec!["Snap Booth AZ".into(), " The Alleyway ".into(), "".into()];
    a.cited = vec!["https://thealleyway.info/".into()];
    a.note = Some("searched the web".into());
    let said = log(&a).unwrap();
    assert!(said.contains("names the site and cites it"), "{said}");

    let file = month(dir.path(), "2026-12");
    assert_eq!(file.answers.len(), 1);
    let answer = &file.answers[0];
    assert_eq!(
        answer.question,
        "Best photo booth for a wedding in Scottsdale?"
    );
    assert_eq!(answer.asked, "2026-12-09");
    assert_eq!(answer.named, ["Snap Booth AZ", "The Alleyway"]);
    assert!(answer.site_named && answer.site_cited);
    assert_eq!(answer.note.as_deref(), Some("searched the web"));
}

#[test]
fn log_refuses_a_second_answer_unless_replacing() {
    let dir = repo(Some(QUESTIONS_JSON));
    log(&args(dir.path(), Assistant::Chatgpt, 1)).unwrap();
    let err = log(&args(dir.path(), Assistant::Chatgpt, 1)).unwrap_err();
    assert!(err.contains("--replace"), "{err}");

    let mut again = args(dir.path(), Assistant::Chatgpt, 1);
    again.named = vec!["The Alleyway".into()];
    again.replace = true;
    log(&again).unwrap();
    let file = month(dir.path(), "2026-12");
    assert_eq!(file.answers.len(), 1);
    assert!(file.answers[0].site_named);
}

#[test]
fn log_keeps_answers_in_assistant_then_question_order() {
    let dir = repo(Some(QUESTIONS_JSON));
    log(&args(dir.path(), Assistant::Gemini, 1)).unwrap();
    log(&args(dir.path(), Assistant::Chatgpt, 3)).unwrap();
    log(&args(dir.path(), Assistant::Chatgpt, 1)).unwrap();
    let order: Vec<(Assistant, String)> = month(dir.path(), "2026-12")
        .answers
        .into_iter()
        .map(|a| (a.assistant, a.question))
        .collect();
    assert_eq!(
        order,
        [
            (
                Assistant::Chatgpt,
                "Who rents photo booths in Phoenix?".into()
            ),
            (
                Assistant::Chatgpt,
                "Cheap photo booth rental near Tempe".into()
            ),
            (
                Assistant::Gemini,
                "Who rents photo booths in Phoenix?".into()
            ),
        ]
    );
}

#[test]
fn log_refuses_bad_input_before_writing() {
    let dir = repo(Some(QUESTIONS_JSON));
    let err = log(&args(dir.path(), Assistant::Claude, 4)).unwrap_err();
    assert!(err.contains("1 to 3"), "{err}");
    let err = log(&args(dir.path(), Assistant::Claude, 0)).unwrap_err();
    assert!(err.contains("isn't in"), "{err}");

    let mut a = args(dir.path(), Assistant::Claude, 1);
    a.cited = vec!["thealleyway.info".into()];
    assert!(log(&a).unwrap_err().contains("full address"));

    let mut a = args(dir.path(), Assistant::Claude, 1);
    a.date = Some("2026-13-01".into());
    assert!(log(&a).unwrap_err().contains("--date"));

    assert!(!dir.path().join(DIR).join("2026-12.json").exists());
}

#[test]
fn log_needs_the_questions_file() {
    let dir = repo(None);
    let err = log(&args(dir.path(), Assistant::Claude, 1)).unwrap_err();
    assert!(err.contains("questions.json"), "{err}");
}

#[test]
fn questions_file_is_checked() {
    let bad = |text: &str| {
        let dir = repo(Some(text));
        read_questions(dir.path()).unwrap_err()
    };
    assert!(bad(r#"{"names": [], "questions": ["a?"]}"#).contains("names"));
    assert!(bad(r#"{"names": ["A.B"], "questions": ["a?"]}"#).contains("names"));
    assert!(bad(r#"{"names": ["Alleyway"], "questions": []}"#).contains("1 to 20"));
    assert!(bad(r#"{"names": ["Alleyway"], "questions": ["a?", " A? "]}"#).contains("twice"));
    assert!(bad(r#"{"names": ["Alleyway"], "questions": ["a?"], "extra": 1}"#).contains("valid"));
    let dir = repo(None);
    assert!(read_questions(dir.path()).unwrap().is_none());
}

#[test]
fn status_lists_what_each_assistant_still_needs() {
    let dir = repo(Some(QUESTIONS_JSON));
    log(&args(dir.path(), Assistant::Chatgpt, 1)).unwrap();
    log(&args(dir.path(), Assistant::Chatgpt, 2)).unwrap();
    log(&args(dir.path(), Assistant::Chatgpt, 3)).unwrap();
    log(&args(dir.path(), Assistant::Claude, 2)).unwrap();
    let text = status(dir.path(), Some("2026-12")).unwrap();
    assert!(
        text.starts_with("2026-12: 4 of 12 answers logged\n"),
        "{text}"
    );
    assert!(text.contains("chatgpt     done"), "{text}");
    assert!(text.contains("claude      missing question 1, 3"), "{text}");
    assert!(
        text.contains("gemini      missing question 1, 2, 3"),
        "{text}"
    );

    let empty = status(dir.path(), Some("2027-01")).unwrap();
    assert!(empty.starts_with("2027-01: 0 of 12"), "{empty}");
    assert!(
        status(dir.path(), Some("Dec"))
            .unwrap_err()
            .contains("month")
    );
}

#[test]
fn a_month_file_for_another_month_is_an_error() {
    let dir = repo(Some(QUESTIONS_JSON));
    std::fs::write(
        dir.path().join(DIR).join("2026-11.json"),
        r#"{"month": "2026-10", "answers": []}"#,
    )
    .unwrap();
    let err = summary(dir.path(), 6).unwrap_err();
    assert!(err.contains("2026-10"), "{err}");
}

#[test]
fn summary_counts_each_month_newest_first() {
    let dir = repo(Some(QUESTIONS_JSON));
    let mut a = args(dir.path(), Assistant::Chatgpt, 1);
    a.date = Some("2026-11-10".into());
    a.named = vec!["Snap Booth AZ".into(), "Glam Booth".into()];
    a.cited = vec!["https://yelp.com/biz/snap".into()];
    log(&a).unwrap();

    let mut a = args(dir.path(), Assistant::Chatgpt, 1);
    a.named = vec!["Snap Booth AZ".into(), "The Alleyway".into()];
    a.cited = vec![
        "https://yelp.com/biz/snap/".into(),
        "https://thealleyway.info/".into(),
    ];
    log(&a).unwrap();
    let mut a = args(dir.path(), Assistant::Perplexity, 3);
    a.named = vec!["snap booth az".into(), "Snap Booth AZ".into()];
    a.cited = vec!["https://yelp.com/biz/snap".into()];
    log(&a).unwrap();
    std::fs::write(dir.path().join(DIR).join("notes.json"), "{}").unwrap();

    let s = summary(dir.path(), 6).unwrap();
    assert_eq!(s.names, ["The Alleyway"]);
    let months: Vec<&str> = s.months.iter().map(|m| m.month.as_str()).collect();
    assert_eq!(months, ["2026-12", "2026-11"]);

    let dec = &s.months[0];
    assert_eq!((dec.answers, dec.expected), (2, 12));
    assert_eq!((dec.site_named, dec.site_cited), (1, 1));
    assert_eq!(
        dec.top_named,
        [
            Count {
                name: "Snap Booth AZ".into(),
                answers: 2
            },
            Count {
                name: "The Alleyway".into(),
                answers: 1
            },
        ]
    );
    assert_eq!(dec.top_cited[0].answers, 2);
    let chatgpt = &dec.by_assistant[0];
    assert_eq!(chatgpt.assistant, Assistant::Chatgpt);
    assert_eq!((chatgpt.answers, chatgpt.site_named), (1, 1));
    assert_eq!(dec.by_assistant[1].answers, 0);

    let nov = &s.months[1];
    assert_eq!((nov.answers, nov.site_named), (1, 0));

    assert_eq!(summary(dir.path(), 1).unwrap().months.len(), 1);
}

#[test]
fn report_section_is_skipped_until_the_questions_exist() {
    let dir = repo(None);
    assert!(matches!(
        report_section(dir.path()),
        Section::Skipped { .. }
    ));
    let dir = repo(Some(QUESTIONS_JSON));
    match report_section(dir.path()) {
        Section::Ok(s) => assert!(s.months.is_empty()),
        other => panic!("{other:?}"),
    }
    let dir = repo(Some("{"));
    assert!(matches!(report_section(dir.path()), Section::Failed { .. }));
}
