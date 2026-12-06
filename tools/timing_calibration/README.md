# 校准器兼容入口

校准器已迁移到 [`tools/input_calibration`](../input_calibration/README.md)。此目录保留旧命令，方便已有书签和说明继续使用：

```sh
python3 tools/timing_calibration/serve.py
```

旧命令会启动同一个 Ghost Race 本地播放器，并使用一致的设置文件、校准页和输入判定。正偏移表示按键事件相对节拍偏晚，判定会从输入时刻减去该值；谱面音符与节拍时间不会被移动。
