pub(super) struct Live<T> {
    confirmed: T,
    in_flight: Option<T>,
    next: Option<T>,
    pub failed: bool,
}

impl<T: PartialEq> Live<T> {
    pub fn new(confirmed: T) -> Self {
        Self {
            confirmed,
            in_flight: None,
            next: None,
            failed: false,
        }
    }

    fn sent_or_confirmed(&self) -> &T {
        self.in_flight.as_ref().unwrap_or(&self.confirmed)
    }

    pub fn value(&self) -> &T {
        self.next
            .as_ref()
            .unwrap_or_else(|| self.sent_or_confirmed())
    }

    pub fn queued(&self) -> bool {
        self.next.is_some()
    }

    pub fn edit(&mut self, value: T) {
        if self.value() != &value {
            self.next = (self.sent_or_confirmed() != &value).then_some(value);
            self.failed = false;
        }
    }

    pub fn start(&mut self) -> Option<&T> {
        if self.in_flight.is_some() {
            return None;
        }
        Some(self.in_flight.insert(self.next.take()?))
    }

    pub fn finish(&mut self, applied: Option<T>) {
        self.in_flight = None;
        if let Some(applied) = applied {
            if self.next.as_ref() == Some(&applied) {
                self.next = None;
            }
            self.confirmed = applied;
        } else {
            self.next = None;
            self.failed = true;
        }
    }
}
