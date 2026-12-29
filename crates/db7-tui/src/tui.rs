//! Реализация интерактивного меню терминального клиента.
//!
//! Обрабатывает нажатия клавиш, отрисовывает экран и восстанавливает режим терминала при выходе.

use db7_err::p;

use std::io::{self, IsTerminal};

use crossterm::{
  cursor::Show,
  event::{self, Event, KeyCode, KeyEventKind, KeyModifiers},
  execute,
  terminal::{EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode},
};
use ratatui::{
  Frame, Terminal,
  backend::CrosstermBackend,
  layout::{Constraint, Layout, Rect},
  style::{Color, Style, Stylize},
  widgets::{Block, List, ListItem, ListState, Paragraph, Wrap},
};

const MENU: [&str; 2] = ["Главная", "Выход"];
const ACCENT: Color = Color::Rgb(130, 225, 204);

/// Запускает терминальный клиент в интерактивном терминале.
/// После выхода восстанавливает режим терминала, экран и курсор.
///
/// Возвращает ошибку, если ввод или вывод не подключён к терминалу либо терминальная операция завершилась с ошибкой.
pub fn run() -> io::Result<()> {
  let stdin_is_terminal: bool = io::stdin().is_terminal();
  let stdout_is_terminal: bool = io::stdout().is_terminal();
  if !stdin_is_terminal || !stdout_is_terminal {
    return Err(db7_err::with_parameters(db7_err::other(p!(Y4FW5TEF3G),
                                                       db7_err::ErrorCode::TuiRequiresInteractiveTerminal,
                                                       "Для TUI нужен интерактивный терминал."),
                                        [db7_err::ErrorParameter::Boolean { name: "stdin_is_terminal", value: stdin_is_terminal },
                                         db7_err::ErrorParameter::Boolean { name: "stdout_is_terminal", value: stdout_is_terminal }]));
  }

  enable_raw_mode().map_err(|error: io::Error| db7_err::with_operation(p!(CQSKgGGgLx), error, "включение режима терминала"))?;
  let _restore_terminal: RestoreTerminal = RestoreTerminal;
  execute!(io::stdout(), EnterAlternateScreen).map_err(|error: io::Error| {
                                                db7_err::with_operation(p!(U6veQ7wuOU), error, "открытие альтернативного экрана")
                                              })?;
  let mut terminal: Terminal<CrosstermBackend<io::Stdout>> =
    Terminal::new(CrosstermBackend::new(io::stdout())).map_err(|error: io::Error| {
                                                        db7_err::with_operation(p!(AOTIqzqFlk), error, "инициализация терминала")
                                                      })?;
  let mut selected: usize = 0;

  loop {
    terminal.draw(|frame: &mut Frame<'_>| draw(frame, selected))
            .map_err(|error: io::Error| db7_err::with_operation(p!(gENaI2G3hf), error, "отрисовка терминала"))?;
    if let Event::Key(key) =
      event::read().map_err(|error: io::Error| db7_err::with_operation(p!(c6Cf1sznhn), error, "чтение события терминала"))?
       && key.kind == KeyEventKind::Press
    {
      match key.code {
        KeyCode::Char('q') => return Ok(()),
        KeyCode::Char('c')
          if key.modifiers
                .contains(KeyModifiers::CONTROL) =>
        {
          return Ok(());
        }
        KeyCode::Enter if selected == 1 => return Ok(()),
        KeyCode::Up | KeyCode::Down => selected = (selected + 1) % MENU.len(),
        _ => {}
      }
    }
  }
}

fn draw(frame: &mut Frame, selected: usize) {
  let [header, body, footer]: [Rect; 3] =
    Layout::vertical([Constraint::Length(2), Constraint::Min(0), Constraint::Length(2)]).areas(frame.area());
  let [menu, content]: [Rect; 2] = if body.width < 48 {
    Layout::vertical([Constraint::Length(4), Constraint::Min(0)]).areas(body)
  } else {
    Layout::horizontal([Constraint::Length(20), Constraint::Min(0)]).spacing(1)
                                                                    .areas(body)
  };

  frame.render_widget(Paragraph::new("db7 tui").style(Style::default().fg(ACCENT)
                                                                      .bold()),
                      header);

  let list: List<'_> = List::new(MENU.map(ListItem::new)).block(panel("Меню"))
                                                         .highlight_symbol("› ")
                                                         .highlight_style(Style::default().fg(Color::Black)
                                                                                          .bg(ACCENT)
                                                                                          .bold());
  let mut state: ListState = ListState::default().with_selected(Some(selected));
  frame.render_stateful_widget(list, menu, &mut state);

  frame.render_widget(Paragraph::new("Подключений нет").block(panel("Главная"))
                                                       .wrap(Wrap { trim: true }),
                      content);
  frame.render_widget(Paragraph::new("↑ ↓ Выбор     Enter Открыть     q / Ctrl+C Выход").wrap(Wrap { trim: true }),
                      footer);
}

fn panel(title: &str) -> Block<'_> {
  Block::bordered().title(title)
                   .border_style(Style::default().fg(Color::DarkGray))
}

/// При освобождении восстанавливает режим терминала, основной экран и видимость курсора.
struct RestoreTerminal;

impl Drop for RestoreTerminal {
  fn drop(&mut self) {
    let _ = disable_raw_mode();
    let _ = execute!(io::stdout(), LeaveAlternateScreen, Show);
  }
}
