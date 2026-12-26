<!-- posql-review: source-branch=g92/integration reviewed-commit=e20e141e522e614944cc1b1bc2b7eddb0a43efdd updated=2026-12-26T11:30:00Z -->
# Review: `g92/integration`

**Commit đã review:** `e20e141` · **Base:** đây là nhánh tích hợp (hợp nhất từ `g92/a-tds`, `g92/b-compiler`, `g92/c-postgres`, `g92/d-integration`, không có tổ tiên chung duy nhất với chúng) — review này chỉ xét các commit **riêng của việc ghép**, không lặp lại nội dung đã review ở từng luồng con (`review/g92/a-tds`, `review/g92/b-compiler`, `review/g92/c-postgres`, `review/g92/d-integration`).

## Các commit riêng của tích hợp

```
addb279  Merge aaaf091 (B) + 2e535fb (C) + 7e3a882 (A) — gộp 4 luồng, không có conflict markers còn sót
ef311aa  test(orm): observe in-flight TLS reads across catalog reload and shutdown  [mã mới]
89870a5  Merge 35758ae (D's get_health fix) vào nhánh ghép
e20e141  docs: publish G9.2 lab evidence, operational limits and four-stream handoff  [tài liệu + evidence/**]
```

## `addb279` — bản ghép chức năng

Gộp sạch ba commit tính năng (A/B/C) cùng tách từ `4997017`/`6c91e36`. **Đã verify bằng cách build và test lại toàn bộ workspace trên đúng commit này** (không chỉ đọc diff):

- `cargo test --locked --workspace`: **170/170 pass** (8 posql-catalog, 50+1 ignored posql-compiler, 22+4 ignored posql-postgres, 48+3 ignored posql-server, 42 posql-tds, 0 posql-core) — khớp chính xác con số "170 test Rust mặc định" mà `docs/g9.2/results.md` công bố.
- `cargo clippy --workspace --all-targets -- -D warnings`: sạch.
- `cargo fmt --check`: sạch (không có diff).
- `cargo test -p posql-postgres --features catalog-lab --lib catalog_lab --no-run`: biên dịch thành công (test thật cần PostgreSQL qua Docker, không chạy được trong phiên review này).

Đây là xác nhận độc lập quan trọng nhất của toàn đợt G9.2: bốn luồng viết song song, tách rời (xem review từng luồng) **thực sự ráp lại build được và toàn bộ test có sẵn đều xanh**, không chỉ theo lời khai của tài liệu.

## `ef311aa` — quan sát đọc dở qua một lần nạp lại/dừng dịch vụ (mã kiểm mới, không sửa gateway)

`tests/clients/orm/overlap92.py` + `tests/clients/orm/tedious/overlap92.mjs`: dựng một **TCP proxy tự viết** (`Relay`/`Handler`) chặn giữa gateway và PG, giữ lại dòng byte phản hồi sau một ngưỡng cố định (65.536 byte) mà **không giải mã nội dung TLS** (proxy chỉ chuyển tiếp byte thô ở tầng PG↔gateway, không đụng vào kênh TDS/TLS phía client — đúng như comment đầu file "The controller never reads TLS contents"). Nhờ đó test có thể:

1. Bắt một phiên Tedious đang đọc dở (dừng ngay sau hàng đầu tiên, `request.pause()`), xác nhận phiên này **vẫn đọc tiếp đúng dữ liệu cũ** (1000 hàng, đúng metadata) sau khi catalog đã sang epoch mới — tức generation cũ không bị hủy giữa chừng chỉ vì có bản mới được công bố, khớp đúng thiết kế "giữ phiên tới khi hoàn tất hoặc hết hạn drain" ở luồng A.
2. Quan sát trình tự sự kiện phía Tedious khi phiên bị rút: `callback` (DONE thành công) phải hoàn tất **trước** sự kiện `ESOCKET`/đóng kết nối — nếu thứ tự đảo ngược, ứng dụng thật có thể coi một kết quả đã hoàn chỉnh là lỗi kết nối.

Đây là phép kiểm bổ sung hợp lý và không tầm thường để viết đúng (phải tự dựng proxy thay vì chỉ gọi thư viện có sẵn), lấp đúng khoảng trống mà kiểm đơn lẻ ở từng luồng (A test nội bộ bằng mock, D test qua container nhưng không chủ động "giữ" một kết nối TLS thật ở giữa request) không phủ tới.

## `89870a5` — merge bản sửa lỗi 1 dòng của D

Đã review nội dung ở `review/g92/d-integration` (sửa `get_health(cid, service[0], "/ready", 200)` → đúng chữ ký 3 tham số). Merge trống về mặt logic, chỉ mang thay đổi đó vào nhánh ghép.

## `e20e141` — tài liệu kết quả + ảnh chụp bằng chứng

88 file thay đổi nhưng áp đảo là JSON trong `docs/evidence/g9/addb279/**` (hơn 30.000 dòng) — đúng như `docs/branch-review.md` đã tự cảnh báo ("đặc biệt `docs/evidence/**`"), **không đọc từng dòng**, chỉ xác nhận đây là dữ liệu kết xuất (hash, log test, bảng ca) đi kèm chứ không phải code. Các file văn bản thật sự đáng đọc:

- `docs/g9.2/results.md` (mới): tự ghi nhận hai phát hiện khi ghép — lỗi BITN/BIT ở cột `Active` làm SqlClient/Dapper mất đồng bộ đọc token (đã sửa ở luồng A, xác nhận lại khi đọc `response.rs`) và chính lỗi `get_health` nêu trên. Cách viết trung thực, không che giấu vấn đề đã gặp trong lúc ghép.
- `docs/contracts.md`: hợp đồng v0.9/CHG-009 chuyển từ "Đang đề xuất" sang chính thức — đúng vì tính năng đã ghép và kiểm xong, không còn ở trạng thái kế hoạch.
- `docs/architecture.md`: thêm sơ đồ luồng dữ liệu SQLBatch/RPC → compiler → postgres → tds khớp với code đã đọc ở ba review luồng A/B/C — không có mô tả sai lệch so với implementation thực tế.

## Rủi ro / góp ý

1. Các con số trong `docs/g9.2/results.md` liên quan tới PostgreSQL thật, image Docker và chạy ba driver thật (84/84 biến thể, 9 ca PG-92, hồi quy 53 bước) **không thể được xác minh lại trong phiên review này** vì không có Docker/PostgreSQL khả dụng trong môi trường review. Phần có thể xác minh độc lập (build, test Rust không cần PG thật, clippy, fmt) đều khớp với tài liệu công bố — đây là tín hiệu tốt cho độ tin cậy của phần còn lại, nhưng không thay thế được việc tái chạy thật.
2. Không phát hiện vấn đề kỹ thuật nào cần chặn trong các commit riêng của tích hợp.

## Kết luận

Việc ghép bốn luồng G9.2 sạch sẽ: không có xung đột hợp nhất bất thường, toàn bộ 170 test Rust sẵn có xanh, clippy/fmt sạch trên bản ghép thật (đã tự chạy lại, không chỉ tin tài liệu), và có thêm một bài kiểm tích hợp thật sự giá trị (`overlap92`) kiểm đúng điểm giao thoa giữa các luồng (đọc dở xuyên qua nạp lại) mà không luồng đơn lẻ nào tự kiểm được. Tài liệu đi kèm trung thực về các lỗi gặp phải trong lúc ghép. Không có gì cần chặn trước khi đưa vào `main`, với lưu ý rằng phần phụ thuộc PostgreSQL/Docker thật chưa được tái xác minh độc lập trong phiên review này.
