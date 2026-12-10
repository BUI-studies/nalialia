<script lang="ts">
  // Walking skeleton: the main window with the one big button.
  // Next: wire "Записати" to the Rust pipeline (capture -> VAD -> whisper ->
  // diarization -> store) through a Tauri command and stream lines back as
  // events.
  type Line = { time: string; speaker: string; text: string; provisional?: boolean };

  let recording = $state(false);
  let lines = $state<Line[]>([]);

  function toggle() {
    recording = !recording;
  }
</script>

<main>
  <header>
    <img src="/logo.png" alt="" class="logo" />
    <h1>nalialia</h1>
  </header>

  <button class:recording onclick={toggle} aria-pressed={recording}>
    <span class="dot"></span>
    {recording ? "Зупинити" : "Записати"}
  </button>

  <section class="transcript" aria-live="polite">
    {#if lines.length === 0}
      <p class="empty">
        {recording ? "Слухаю… слова з'являтимуться тут." : "Натисніть «Записати», і розмова з'явиться тут із таймкодами."}
      </p>
    {:else}
      {#each lines as line}
        <p class="line">
          <span class="time">[{line.time}]</span>
          <span class="speaker" class:provisional={line.provisional}>{line.speaker}:</span>
          {line.text}
        </p>
      {/each}
    {/if}
  </section>
</main>

<style>
  main {
    max-width: 860px;
    margin: 0 auto;
    padding: 24px 16px;
    display: flex;
    flex-direction: column;
    gap: 20px;
    height: 100vh;
    box-sizing: border-box;
  }
  header {
    display: flex;
    align-items: center;
    gap: 12px;
  }
  .logo {
    width: 48px;
    height: 48px;
  }
  h1 {
    margin: 0;
    font-size: 28px;
    letter-spacing: -0.5px;
  }
  button {
    align-self: flex-start;
    display: inline-flex;
    align-items: center;
    gap: 10px;
    font: inherit;
    font-size: 18px;
    font-weight: 600;
    padding: 12px 22px;
    border-radius: 999px;
    border: 2px solid var(--fg);
    background: var(--accent);
    color: #fff;
    cursor: pointer;
  }
  button.recording {
    background: var(--bg-raised);
    color: var(--fg);
  }
  .dot {
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: #fff;
  }
  button.recording .dot {
    background: var(--accent);
    animation: pulse 1s infinite alternate;
  }
  @keyframes pulse {
    to {
      opacity: 0.3;
    }
  }
  .transcript {
    flex: 1;
    overflow-y: auto;
    background: var(--bg-raised);
    border-radius: 12px;
    padding: 16px;
  }
  .empty {
    color: var(--muted);
  }
  .line {
    margin: 0 0 8px;
    line-height: 1.5;
  }
  .time {
    color: var(--muted);
    font-variant-numeric: tabular-nums;
  }
  .speaker {
    font-weight: 600;
  }
  .speaker.provisional {
    color: var(--muted);
  }
</style>
