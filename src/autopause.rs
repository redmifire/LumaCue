use crate::*;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
};

enum Command {
    Order(Vec<String>),
    Release,
    Finish(Sender<()>),
}

pub struct Controller {
    tx: Sender<Command>,
    status: Arc<Mutex<String>>,
}
impl Controller {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel();
        let status = Arc::new(Mutex::new(String::new()));
        let report = status.clone();
        thread::spawn(move || {
            media::init();
            run(rx, report);
        });
        Self { tx, status }
    }
    pub fn hold(&self, players: Vec<String>) {
        let _ = self.tx.send(Command::Order(players));
    }
    pub fn release(&self) {
        let _ = self.tx.send(Command::Release);
    }
    pub fn status(&self) -> String {
        self.status.lock().unwrap().clone()
    }
    pub fn finish(&self) {
        let (tx, rx) = mpsc::channel();
        if self.tx.send(Command::Finish(tx)).is_ok() {
            let _ = rx.recv_timeout(Duration::from_secs(2));
        }
    }
}

trait Device {
    fn status(&self) -> Result<i32>;
    fn send(&self, play: bool) -> Result<bool>;
}
struct Bound {
    session: Session,
    title: String,
}
fn title(s: &Session) -> Result<String> {
    Ok(s.TryGetMediaPropertiesAsync()?.join()?.Title()?.to_string())
}
impl Device for Bound {
    fn status(&self) -> Result<i32> {
        Ok(self.session.GetPlaybackInfo()?.PlaybackStatus()?.0)
    }
    fn send(&self, play: bool) -> Result<bool> {
        // Keep the original COM object. Never look up a replacement by app ID.
        if !self.title.is_empty() {
            ensure!(
                title(&self.session)? == self.title,
                "Содержимое плеера изменилось"
            );
        }
        let status = self.status()?;
        if play && status == 5 {
            Ok(self.session.TryPlayAsync()?.join()?)
        } else if !play && status == 4 {
            Ok(self.session.TryPauseAsync()?.join()?)
        } else {
            Ok(false)
        }
    }
}

fn choose<T>(
    ids: &[String],
    sessions: &[(String, T)],
    status: impl Fn(&T) -> Result<i32>,
) -> Result<Option<usize>> {
    for id in ids {
        let mut selected = None;
        for (i, (name, s)) in sessions.iter().enumerate() {
            if name == id && status(s)? == 4 {
                ensure!(
                    selected.is_none(),
                    "В {id} играет несколько вкладок. Выбери один источник."
                );
                selected = Some(i);
            }
        }
        if selected.is_some() {
            return Ok(selected);
        }
    }
    Ok(None)
}
fn select(ids: &[String]) -> Result<Option<(String, Bound)>> {
    let manager = Manager::RequestAsync()?.join()?;
    let mut list = manager
        .GetSessions()?
        .into_iter()
        .filter_map(|s| {
            let id = s.SourceAppUserModelId().ok()?.to_string();
            let lower = id.to_lowercase();
            if lower.contains("msedgewebview2")
                || lower == "lumacue.exe"
                || lower.contains("tearin-bot")
            {
                return None;
            }
            Some((id, s))
        })
        .collect::<Vec<_>>();
    let Some(i) = choose(ids, &list, |s| Ok(s.GetPlaybackInfo()?.PlaybackStatus()?.0))? else {
        return Ok(None);
    };
    let (id, session) = list.swap_remove(i);
    let title = title(&session)?;
    Ok(Some((id, Bound { session, title })))
}

#[derive(PartialEq, Debug, Clone, Copy)]
enum Phase {
    Idle,
    Finding,
    Pausing,
    Held,
    Manual,
    Returning,
    Failed,
}
struct State<D> {
    phase: Phase,
    target: Option<D>,
    name: String,
    players: Vec<String>,
    attempts: u8,
    elapsed: u8,
    releasing: bool,
    pause_accepted: bool,
    message: String,
}
impl<D: Device> State<D> {
    fn new() -> Self {
        Self {
            phase: Phase::Idle,
            target: None,
            name: String::new(),
            players: vec![],
            attempts: 0,
            elapsed: 0,
            releasing: false,
            pause_accepted: false,
            message: String::new(),
        }
    }
    fn enter(&mut self, phase: Phase, message: String) {
        self.phase = phase;
        self.elapsed = 0;
        self.attempts = 0;
        self.message = message;
        if matches!(
            phase,
            Phase::Idle | Phase::Manual | Phase::Failed | Phase::Finding
        ) {
            self.target = None;
            self.pause_accepted = false;
        }
    }
    fn order(&mut self, players: Vec<String>) {
        self.releasing = false;
        self.players = players;
        if self.phase == Phase::Held
            && self.target.as_ref().and_then(|d| d.status().ok()) == Some(4)
        {
            self.enter(Phase::Manual, String::new());
        }
        match self.phase {
            Phase::Held | Phase::Pausing | Phase::Finding => return,
            Phase::Returning => {
                self.enter(Phase::Pausing, format!("Проверяю паузу · {}", self.name));
                return;
            }
            _ => {}
        }
        if self.players.is_empty() {
            self.enter(Phase::Failed, "Выбери плеер для автопаузы".into())
        } else {
            self.enter(Phase::Finding, "Ищу активный плеер".into())
        }
    }
    fn release(&mut self) {
        self.releasing = true;
        match self.phase {
            Phase::Held => self.enter(
                Phase::Returning,
                format!("Возвращаю музыку · {}", self.name),
            ),
            Phase::Returning => {}
            Phase::Pausing if self.attempts > 0 => {}
            _ => self.enter(Phase::Idle, String::new()),
        }
    }
    fn delay(&self) -> Option<Duration> {
        match self.phase {
            Phase::Finding | Phase::Pausing | Phase::Returning => Some(Duration::from_millis(150)),
            Phase::Held => Some(Duration::from_millis(500)),
            _ => None,
        }
    }
    fn step(&mut self, find: impl FnOnce(&[String]) -> Result<Option<(String, D)>>) {
        if self.phase == Phase::Finding {
            match find(&self.players) {
                Ok(Some((name, device))) => {
                    self.target = Some(device);
                    self.name = name;
                    self.enter(Phase::Pausing, format!("Ставлю на паузу · {}", self.name));
                }
                other => {
                    self.elapsed += 1;
                    if self.elapsed >= 6 {
                        let reason = match other {
                            Err(e) => format!("Не удалось выбрать плеер · {e}"),
                            _ => "Нет играющих плееров из списка".into(),
                        };
                        self.enter(Phase::Failed, reason);
                    }
                    return;
                }
            }
        }
        let Some(device) = &self.target else { return };
        self.elapsed = self.elapsed.saturating_add(1);
        let status = device.status().ok();
        if self.phase == Phase::Held {
            if status == Some(4) || status == Some(3) {
                self.enter(Phase::Manual, format!("Ручное управление · {}", self.name));
            }
            return;
        }
        let play = self.phase == Phase::Returning;
        if play && status == Some(4) {
            self.enter(Phase::Idle, format!("Музыка играет · {}", self.name));
            return;
        }
        if !play && status == Some(5) {
            if !self.pause_accepted {
                self.enter(Phase::Manual, "Плеер уже был на паузе".into());
            } else {
                self.enter(Phase::Held, format!("Музыка на паузе · {}", self.name));
                if self.releasing {
                    self.release()
                }
            }
            return;
        }
        if !play && self.releasing {
            if self.elapsed >= 6 {
                self.enter(Phase::Idle, String::new())
            }
            return;
        }
        if status == Some(3) || self.elapsed >= if play { 36 } else { 14 } {
            self.enter(
                Phase::Failed,
                format!(
                    "Не удалось подтвердить {} · {}",
                    if play { "запуск" } else { "паузу" },
                    self.name
                ),
            );
            return;
        }
        if status == Some(if play { 5 } else { 4 })
            && self.attempts < 3
            && (self.elapsed == 1 || self.elapsed.is_multiple_of(4))
        {
            match device.send(play) {
                Ok(accepted) => {
                    if !play && accepted {
                        self.pause_accepted = true;
                    }
                    self.attempts += 1;
                }
                Err(e) => {
                    self.attempts += 1;
                    self.message = format!("Ошибка управления · {e}");
                }
            }
        }
    }
}
fn run(rx: Receiver<Command>, report: Arc<Mutex<String>>) {
    let mut state = State::<Bound>::new();
    let mut finish = None;
    loop {
        let msg = match state.delay() {
            Some(wait) => rx.recv_timeout(wait),
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match msg {
            Ok(Command::Order(players)) => state.order(players),
            Ok(Command::Release) => state.release(),
            Ok(Command::Finish(done)) => {
                finish = Some(done);
                state.release()
            }
            Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
        state.step(select);
        let mut current = report.lock().unwrap();
        if *current != state.message {
            current.clone_from(&state.message)
        }
        if finish.is_some() && state.delay().is_none() {
            if let Some(done) = finish.take() {
                let _ = done.send(());
            }
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;
    struct Fake {
        state: Cell<i32>,
        sent: RefCell<Vec<bool>>,
        ignore: Cell<bool>,
    }
    impl Device for Rc<Fake> {
        fn status(&self) -> Result<i32> {
            ensure!(self.state.get() >= 0, "offline");
            Ok(self.state.get())
        }
        fn send(&self, play: bool) -> Result<bool> {
            self.sent.borrow_mut().push(play);
            if !self.ignore.get() {
                self.state.set(if play { 4 } else { 5 })
            }
            Ok(true)
        }
    }
    fn start(ignore: bool) -> (State<Rc<Fake>>, Rc<Fake>) {
        let player = Rc::new(Fake {
            state: Cell::new(4),
            sent: RefCell::default(),
            ignore: Cell::new(ignore),
        });
        let mut s = State::new();
        s.order(vec!["A".into()]);
        s.step(|_| Ok(Some(("A".into(), player.clone()))));
        (s, player)
    }
    fn tick(s: &mut State<Rc<Fake>>) {
        s.step(|_| panic!("reselected unrelated player"))
    }
    #[test]
    fn priority_skips_paused_and_rejects_ambiguous_tabs() {
        let ids = vec!["Zen".to_string(), "Spotify".to_string()];
        let list = [
            ("Unrelated".into(), 4),
            ("Spotify".into(), 4),
            ("Zen".into(), 5),
            ("Zen".into(), 4),
        ];
        assert_eq!(choose(&ids, &list, |n| Ok(*n)).unwrap(), Some(3));
        assert_eq!(choose(&ids, &list[..3], |n| Ok(*n)).unwrap(), Some(1));
        assert!(choose(&ids, &list, |_| Ok(4)).is_err());
        assert_eq!(choose(&ids, &list, |_| Ok(5)).unwrap(), None);
    }
    #[test]
    fn ignores_success_without_actual_pause_and_retries_play() {
        let (mut s, p) = start(true);
        assert_eq!(s.phase, Phase::Pausing);
        p.ignore.set(false);
        for _ in 0..4 {
            tick(&mut s)
        }
        assert_eq!(s.phase, Phase::Held);
        p.ignore.set(true);
        s.release();
        tick(&mut s);
        assert_eq!(s.phase, Phase::Returning);
        p.ignore.set(false);
        for _ in 0..4 {
            tick(&mut s)
        }
        assert_eq!(s.phase, Phase::Idle);
        assert_eq!(*p.sent.borrow(), [false, false, true, true]);
    }
    #[test]
    fn manual_restart_then_manual_pause_survives_end() {
        let (mut s, p) = start(false);
        tick(&mut s);
        p.state.set(4);
        tick(&mut s);
        assert_eq!(s.phase, Phase::Manual);
        p.state.set(5);
        s.release();
        tick(&mut s);
        assert_eq!(*p.sent.borrow(), [false]);
    }
    #[test]
    fn next_order_rearms_after_override() {
        let (mut s, p) = start(false);
        tick(&mut s);
        p.state.set(4);
        tick(&mut s);
        s.order(vec!["A".into()]);
        s.step(|_| Ok(Some(("A".into(), p.clone()))));
        tick(&mut s);
        assert_eq!(s.phase, Phase::Held);
        assert_eq!(*p.sent.borrow(), [false, false]);
    }
    #[test]
    fn missing_session_recovers_without_selecting_another() {
        let (mut s, p) = start(false);
        tick(&mut s);
        s.release();
        p.state.set(-1);
        for _ in 0..3 {
            tick(&mut s)
        }
        p.state.set(5);
        tick(&mut s);
        tick(&mut s);
        assert_eq!(s.phase, Phase::Idle);
        assert_eq!(*p.sent.borrow(), [false, true]);
    }
    #[test]
    fn new_order_cancels_pending_resume() {
        let (mut s, p) = start(false);
        tick(&mut s);
        p.ignore.set(true);
        s.release();
        tick(&mut s);
        s.order(vec!["A".into()]);
        for _ in 0..10 {
            tick(&mut s)
        }
        assert_eq!(s.phase, Phase::Held);
        assert_eq!(*p.sent.borrow(), [false, true]);
    }
    #[test]
    fn retries_are_bounded_and_do_not_create_resume_rights() {
        let (mut s, p) = start(true);
        for _ in 0..20 {
            tick(&mut s)
        }
        assert_eq!(s.phase, Phase::Failed);
        s.release();
        tick(&mut s);
        assert_eq!(*p.sent.borrow(), [false, false, false]);
    }
}
