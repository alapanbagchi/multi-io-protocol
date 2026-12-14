//! Element locator parsing shared by UIA lookup and tests.

/// Property lookup strategy encoded by an element locator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocatorKind {
    /// Explicit `id:<AutomationId>` locator.
    AutomationId,
    /// Explicit `name:<Name>` locator.
    Name,
    /// Plain locator: tries AutomationId first, then falls back to Name.
    Plain,
}

/// Parses a UTF-8 locator into its lookup strategy and search text.
#[must_use]
pub fn parse_locator(locator: &str) -> (LocatorKind, &str) {
    let trimmed = locator.trim();
    if let Some(rest) = trimmed.strip_prefix("id:") {
        (LocatorKind::AutomationId, rest.trim())
    } else if let Some(rest) = trimmed.strip_prefix("name:") {
        (LocatorKind::Name, rest.trim())
    } else {
        (LocatorKind::Plain, trimmed)
    }
}
