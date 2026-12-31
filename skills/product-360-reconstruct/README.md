# product-360-reconstruct

照片 / 视频 → 可编辑 Ling 模型 → 360° 预测的 DSH 技能。

- `SKILL.md`：完整工作流（证据采集、尺度门禁、建模、渲染对比、360° 验证、交付）。
- `scripts/product360.py`：抽帧、拼图、网格、参考对比、GIF。
- **已安装副本**：`~/.dsh/skills/product-360-reconstruct/` 内还带有 `engine/`，是免安装的 LingMo 引擎（exe + DLL + lib + docs + examples），agent 可以直接运行。
- **仓库副本**（本目录）：保存技能文本与脚本；引擎由仓库的 `dist/win64` 或 `scripts/install_skill.ps1` 提供。

重新安装/更新技能：

```powershell
# 需要先让 cargo 可用（例如把 MSYS2 ucrt64\bin 放进 PATH）
.\scripts\install_skill.ps1
```

安装脚本会：
1. `cargo build --release`
2. 生成自包含 Windows 包 `dist/win64`（exe + 运行 DLL + 资源）
3. 复制技能文本、脚本和 `engine/` 到 `~/.dsh/skills/product-360-reconstruct`

用法示例：

> 用 product-360-reconstruct 技能，把这个视频里的产品重建成 3D 模型，生成 360° 展示图；产品宽度是 120 mm。

精度说明：单张照片/单视角视频无法证明被遮挡的结构和绝对尺寸；技能会要求尺度依据，或明确标注“尺度未校准/推断区域”。
