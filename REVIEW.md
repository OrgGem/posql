<!-- posql-review: source-branch=plan/g8.1 reviewed-commit=d601ffd30f1efee84bd48c2fef3efdb4b839f529 updated=2026-12-26T03:59:38Z -->
# Review: `plan/g8.1`

**Commit đã review:** `d601ffd` · **So với:** `review/g8-order-admission` (nhánh cha thực sự, không phải `main`)

## Phạm vi thay đổi

Branch này **không chứa thay đổi mã nguồn Rust hay test**. Toàn bộ diff (19 file, +1734/-1) là tài liệu kế hoạch cho milestone G8.1:

- `docs/g8.1.md`, `docs/g8.1/{acceptance,limits,operations,performance,postgres}.md` — kế hoạch 4 luồng A/B/C/D, điều kiện nghiệm thu, lịch phối hợp.
- `docs/decisions/0005-g8.1.md` — ADR giữ 5 crate và 2 hồ sơ SQL của G8.
- `docs/g8.1/baseline/{pg-review,review-checks}.json` — số liệu baseline đo trước khi bắt đầu (dùng để so sánh hồi quy sau này).
- Cập nhật nhỏ ở `docs/architecture.md`, `docs/contracts.md`, `docs/coordination.md`, `docs/plan.md`, `docs/status.md`, `docs/streams/*.md` để trỏ tới kế hoạch mới.

## Nhận xét code flow / tính năng

- Không có code flow để review vì không có code. Đây đúng là một "planning commit" — khớp với cách đặt tên `plan/*` và cách tài liệu G8.1 tự trích dẫn nó làm điểm xuất phát ("Đã đẩy kế hoạch").
- Nội dung kế hoạch nhất quán với những gì sau đó được triển khai thật trên `review/g8.1-performance` (đã review riêng ở lần trước): đúng 4 luồng, đúng các mục P1/P2 nêu trong `g8.1.md` (fair reservation V1, bounded logging V3, row cap V2, IP policy V4, TLS V5) đều có mặt trong code triển khai.
- `docs/g8.1/baseline/*.json` là dữ liệu đo baseline hợp lệ để dùng làm mốc so sánh — không phát hiện gì bất thường về cấu trúc.

## Rủi ro / góp ý

Không có rủi ro kỹ thuật. Góp ý duy nhất: vì đây chỉ là tài liệu, cân nhắc không cần một review branch riêng cho các commit thuần kế hoạch trong tương lai — review có giá trị nhất khi có code/test đi kèm (xem review của `g91/integration`).

**Kết luận:** An toàn, không cần hành động gì thêm.
