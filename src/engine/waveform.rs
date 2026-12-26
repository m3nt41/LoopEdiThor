const COLUMNS: usize = 96;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Peak {
    pub low: f32,
    pub high: f32,
}

impl Peak {
    pub fn add(&mut self, sample: f32) {
        self.low = self.low.min(sample);
        self.high = self.high.max(sample);
    }

    fn merge(&mut self, other: Self) {
        self.low = self.low.min(other.low);
        self.high = self.high.max(other.high);
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Waveform {
    columns: [Peak; COLUMNS],
    len: usize,
}

impl Default for Waveform {
    fn default() -> Self {
        Self {
            columns: [Peak::default(); COLUMNS],
            len: 0,
        }
    }
}

impl Waveform {
    pub fn columns(&self) -> &[Peak] {
        &self.columns[..self.len]
    }
}

#[derive(Default)]
pub(super) struct Preview {
    pub visible: Waveform,
    pub dirty: bool,
    pending: Waveform,
    pages: usize,
    next: usize,
}

impl Preview {
    pub fn update(&mut self, pages: usize, budget: usize, peak: impl Fn(usize) -> Peak) {
        if self.pages == 0 {
            if !self.dirty || pages == 0 {
                return;
            }
            self.pending = Waveform {
                len: pages.min(COLUMNS),
                ..Waveform::default()
            };
            self.pages = pages;
            self.next = 0;
            self.dirty = false;
        }
        // Spread the overview of long loops over successive audio blocks.
        let end = self.pages.min(self.next + budget);
        for page in self.next..end {
            let column = page * self.pending.len / self.pages;
            self.pending.columns[column].merge(peak(page));
        }
        self.next = end;
        if self.next == self.pages {
            self.visible = self.pending;
            self.pages = 0;
        }
    }
}
