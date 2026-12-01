use mania_audio::{AnalysisConfig, StreamingAnalyzer};
use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

struct CountingAllocator;

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);
static ALLOCATED_BYTES: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        ALLOCATED_BYTES.fetch_add(layout.size(), Ordering::Relaxed);
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        System.dealloc(pointer, layout)
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
        ALLOCATED_BYTES.fetch_add(size, Ordering::Relaxed);
        System.realloc(pointer, layout, size)
    }
}

#[global_allocator]
static GLOBAL: CountingAllocator = CountingAllocator;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let seconds = std::env::args()
        .nth(1)
        .and_then(|value| value.parse::<usize>().ok())
        .unwrap_or(30);
    let sample_rate = 44_100_u32;
    let pcm = fixture(seconds, sample_rate);
    ALLOCATIONS.store(0, Ordering::Relaxed);
    ALLOCATED_BYTES.store(0, Ordering::Relaxed);

    let mut analyzer = StreamingAnalyzer::new(sample_rate, AnalysisConfig::default())?;
    for chunk in pcm.chunks(4096) {
        analyzer.push(chunk);
    }
    let result = analyzer.finish();
    let allocations = ALLOCATIONS.load(Ordering::Relaxed);
    let allocated_bytes = ALLOCATED_BYTES.load(Ordering::Relaxed);
    println!(
        "{{\"allocations\":{allocations},\"allocated_bytes\":{allocated_bytes},\"onsets\":{},\"bpm\":{}}}",
        result.onsets.len(), result.bpm
    );
    Ok(())
}

fn fixture(seconds: usize, sample_rate: u32) -> Vec<f32> {
    let mut pcm = vec![0.0; seconds.saturating_mul(sample_rate as usize)];
    let mut beat = 0;
    while beat < pcm.len() {
        for index in 0..120.min(pcm.len() - beat) {
            pcm[beat + index] = (-(index as f32) / 18.0).exp() * 0.8;
        }
        beat += (sample_rate as usize) / 2;
    }
    pcm
}
