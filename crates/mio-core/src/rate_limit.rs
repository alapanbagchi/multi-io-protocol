//! Deterministic per-seat token-bucket rate limiting.

const NANOS_PER_SEC: f64 = 1_000_000_000.0;

/// Rate-limit quotas for a seat.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimitConfig {
    /// Maximum pointer-bearing frames per second.
    pub pointer_frames_per_sec: u32,
    /// Maximum key/text events per second.
    pub key_events_per_sec: u32,
}

impl Default for RateLimitConfig {
    fn default() -> Self {
        Self {
            pointer_frames_per_sec: 500,
            key_events_per_sec: 120,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct TokenBucket {
    tokens: f64,
    capacity: f64,
    rate_per_sec: f64,
}

impl TokenBucket {
    fn new(rate_per_sec: u32) -> Self {
        let capacity = f64::from(rate_per_sec);
        Self {
            tokens: capacity,
            capacity,
            rate_per_sec: capacity,
        }
    }

    fn refill(&mut self, elapsed_ns: u64) {
        if self.rate_per_sec <= 0.0 {
            return;
        }
        let added = elapsed_ns as f64 * self.rate_per_sec / NANOS_PER_SEC;
        self.tokens = (self.tokens + added).min(self.capacity);
    }

    fn can_consume(&self, count: u32) -> bool {
        self.tokens >= f64::from(count)
    }

    fn consume(&mut self, count: u32) {
        self.tokens = (self.tokens - f64::from(count)).max(0.0);
    }
}

/// Token-bucket limiter driven by caller-supplied monotonic nanoseconds.
#[derive(Debug, Clone)]
pub struct SeatRateLimiter {
    config: RateLimitConfig,
    pointer: TokenBucket,
    keys: TokenBucket,
    last_refill_ns: u64,
}

impl SeatRateLimiter {
    /// Creates a limiter with full buckets at `now_ns`.
    #[must_use]
    pub fn new(config: RateLimitConfig, now_ns: u64) -> Self {
        Self {
            config,
            pointer: TokenBucket::new(config.pointer_frames_per_sec),
            keys: TokenBucket::new(config.key_events_per_sec),
            last_refill_ns: now_ns,
        }
    }

    /// Returns the configured quotas.
    #[must_use]
    pub const fn config(&self) -> RateLimitConfig {
        self.config
    }

    /// Refills both buckets based on the elapsed monotonic time.
    fn refill(&mut self, now_ns: u64) {
        let elapsed = now_ns.saturating_sub(self.last_refill_ns);
        if elapsed > 0 {
            self.pointer.refill(elapsed);
            self.keys.refill(elapsed);
            self.last_refill_ns = now_ns;
        }
    }

    /// Attempts to consume `pointer_frames` and `key_events` atomically.
    ///
    /// Returns `false` without consuming anything if either bucket is short.
    pub fn try_consume(&mut self, now_ns: u64, pointer_frames: u32, key_events: u32) -> bool {
        self.refill(now_ns);
        if !self.pointer.can_consume(pointer_frames) || !self.keys.can_consume(key_events) {
            return false;
        }
        self.pointer.consume(pointer_frames);
        self.keys.consume(key_events);
        true
    }

    /// Attempts to consume one pointer frame token.
    pub fn try_consume_pointer_frame(&mut self, now_ns: u64) -> bool {
        self.try_consume(now_ns, 1, 0)
    }

    /// Attempts to consume one key event token.
    pub fn try_consume_key_event(&mut self, now_ns: u64) -> bool {
        self.try_consume(now_ns, 0, 1)
    }
}
