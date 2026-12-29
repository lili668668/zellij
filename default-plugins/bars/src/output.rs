#[cfg(not(test))]
pub fn emit(text: &str) {
    print!("{}", text);
}

#[cfg(not(test))]
pub fn send_command(command: impl FnOnce()) {
    command();
}

#[cfg(test)]
thread_local! {
    static CAPTURED: std::cell::RefCell<String> = std::cell::RefCell::new(String::new());
}

#[cfg(test)]
pub fn emit(text: &str) {
    CAPTURED.with(|captured| captured.borrow_mut().push_str(text));
}

#[cfg(test)]
pub fn send_command(command: impl FnOnce()) {
    CAPTURED.with(|captured| {
        assert!(
            captured.borrow().is_empty(),
            "the host reads a command and the drawing before it as one message and drops both"
        )
    });
    command();
}

#[cfg(test)]
pub fn take_captured() -> String {
    CAPTURED.with(|captured| std::mem::take(&mut *captured.borrow_mut()))
}
