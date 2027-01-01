# 设计简报：桌面无线充电支架

这是 `product-360-reconstruct` 技能“纯文字需求”入口的一个可复现示例。它不是用户提供的真实商品需求；尺寸与细节是演示用的假设。

## 原始文字需求

> 做一个桌面无线充电支架，深灰色哑光塑料，圆角方形底座，正面有挡边，背面有无线充电盘，背面底部有一个充电接口。

## 产品理解

- 产品类别：桌面无线充电支架。
- 用途/场景：放在桌面，手机靠在支架上，背面充电盘对准手机背部。
- 朝向：正面朝 -Y，顶部 +Z，右侧 +X。
- 比例：宽:深:总高 ≈ 100:90:95（mm）。
- 必要特征：
  - [x] 圆角方形底座；
  - [x] 前挡边；
  - [x] 竖直靠背；
  - [x] 靠背正面的圆形无线充电盘（50 mm 直径）；
  - [x] 靠背底部后侧的简化充电接口（圆形通孔，不是精确的 USB-C 矩形口）。
- 颜色/材质：深灰色 `#4b5563`，渲染时使用 `matte` 材质。
- 明确要求：只有文字需求；没有真实尺寸、图片或标尺。
- AI 推断：
  - 底座宽 100 mm、深 90 mm、厚 10 mm；
  - 靠背高 85 mm、厚 8 mm；
  - 挡边高 18 mm、厚 8 mm；
  - 所有尺寸均为假设，**绝对尺度未校准**。

## 未建模 / 后续可加

- 防滑脚垫；
- 无线充电指示灯、logo、散热孔；
- 精确的 USB-C 矩形接口；
- 电源线、适配器；
- 靠背倾角（当前为竖直靠背）。

## 生成与渲染

```powershell
lingmo run examples\desk-charger.ling --json
lingmo render examples\desk-charger.ling --view iso --width 1600 --height 1200 --material matte --out docs\assets\desk-charger-hero.png
```

MCP 走 `ling_run` / `ling_render`，参数同上。模型为 `examples/desk-charger.ling`。
