(function (root) {
  'use strict';

  const PREVIEW_LENGTH_SECONDS = 12;

  function create(audio, onChange) {
    let requestId = 0;
    let previewEnd = 0;
    let status = 'idle';
    let playing = false;
    let pendingMetadata = null;

    function report(nextStatus, isPlaying) {
      status = nextStatus;
      playing = isPlaying;
      onChange({ status, playing });
    }

    function removePendingMetadata() {
      if (!pendingMetadata) return;
      audio.removeEventListener('loadedmetadata', pendingMetadata);
      pendingMetadata = null;
    }

    function stopAtPreviewEnd() {
      if (!previewEnd || audio.currentTime < previewEnd) return;
      previewEnd = 0;
      report('试听片段播放完毕', false);
      audio.pause();
    }

    audio.addEventListener('timeupdate', stopAtPreviewEnd);
    audio.addEventListener('pause', () => {
      if (playing) report('已暂停', false);
    });
    audio.addEventListener('error', () => report('音频加载失败', false));

    function play(source, previewTimeMs) {
      const currentRequest = ++requestId;
      removePendingMetadata();
      audio.pause();
      previewEnd = 0;
      report('正在载入试听', false);
      audio.src = source;
      pendingMetadata = () => {
        if (currentRequest !== requestId) return;
        removePendingMetadata();
        const duration = audio.duration;
        if (!Number.isFinite(duration) || duration <= 0) {
          report('无法读取音频时长', false);
          return;
        }

        const clipLength = Math.min(PREVIEW_LENGTH_SECONDS, duration);
        const latestStart = Math.max(0, duration - clipLength);
        const requestedStart = Number.isFinite(previewTimeMs) && previewTimeMs >= 0
          ? previewTimeMs / 1000
          : Math.min(latestStart, duration * 0.25);
        const start = Math.min(requestedStart, latestStart);
        previewEnd = start + clipLength;
        audio.currentTime = start;
        audio.play().then(() => {
          if (currentRequest === requestId) report('正在试听', true);
        }).catch(() => {
          if (currentRequest === requestId) report('点击试听开始播放', false);
        });
      };
      audio.addEventListener('loadedmetadata', pendingMetadata);
      audio.load();
      if (audio.readyState >= 1) pendingMetadata();
    }

    function pause() {
      requestId += 1;
      if (pendingMetadata) {
        removePendingMetadata();
        previewEnd = 0;
      }
      audio.pause();
      report('已暂停', false);
    }

    function resume() {
      if (!previewEnd || audio.currentTime >= previewEnd) return false;
      const currentRequest = ++requestId;
      audio.play().then(() => {
        if (currentRequest === requestId) report('正在试听', true);
      }).catch(() => {
        if (currentRequest === requestId) report('点击试听开始播放', false);
      });
      return true;
    }

    function stop(clearSource = false) {
      requestId += 1;
      removePendingMetadata();
      previewEnd = 0;
      audio.pause();
      if (clearSource) {
        audio.removeAttribute('src');
        audio.load();
      }
      report('试听已停止', false);
    }

    function setVolume(value) {
      audio.volume = Math.max(0, Math.min(1, Number(value)));
    }

    function isPlaying() {
      return status === '正在试听' && !audio.paused;
    }

    function canResume() {
      return previewEnd > 0 && audio.currentTime < previewEnd;
    }

    return { play, pause, resume, stop, setVolume, isPlaying, canResume };
  }

  root.SongPreview = { create };
})(window);
