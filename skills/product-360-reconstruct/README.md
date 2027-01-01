# product-360-reconstruct

文字 / 参考图 / 照片 / 视频 → 可编辑 Ling 模型 → 商业产品渲染 + 360° 预测的 DSH 技能。

- `SKILL.md`：完整工作流（文字需求简报、参考图/照片/视频证据采集、尺度门禁、建模、商业渲染、360° 验证、交付）。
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

> 用 product-360-reconstruct 技能，把这个视频里的产品重建成 3D 模型，生成 360° 展示图和一张金属材质商品图；产品宽度是 120 mm。

> 用 product-360-reconstruct 技能，根据这段文字描述做一个桌面无线充电支架，出一张商用产品渲染图；没有给尺寸的部分按比例模型处理并标明假设。

> 用 product-360-reconstruct 技能，把这几张参考图里的产品做成可编辑模型，再做商业渲染和 360° 转台。

精度说明：纯文字、单张照片或单视角视频无法证明被遮挡的结构和绝对尺寸；技能会要求尺度依据，或明确标注“尺度未校准/推断区域”。商业渲染的材质与地面投影是外观近似，不是 PBR/HDRI 或物理仿真。
