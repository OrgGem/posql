<!-- posql-review: source-branch=g98/a-tds reviewed-commit=7905f1cc963ffa0c8652fa5a2e66fb2d346168ce updated=2026-12-31T17:11:32Z -->

# Review `g98/a-tds` (G9.8 — tải quan hệ và scalar có thứ tự)

## Nền và cách nhánh này ghép

`g98/a-tds` tách từ `plan/g9.8@a5db713`. Giống G9.7, bốn nhánh triển khai (`a-tds`, `b-compiler`, `c-postgres`, `d-integration`) cross-merge liên tục trong suốt milestone — không nhánh nào là tổ tiên thật của nhánh khác (`git merge-base --is-ancestor` thất bại theo mọi chiều giữa bốn nhánh). Vì vậy danh sách commit "riêng của A" dưới đây lấy bằng tiền tố message (`feat(server)`, `test(tds)`, `test(orm)`, `test(server)`) và đường dẫn file, không chỉ bằng độ bao phủ nhánh:

- `fc33af0` feat(server): bật khung TDS format 8, kiểm slot khối và hàng theo vị trí trong catalog-lab — commit gốc của luồng A.
- `97de034`, `9eb1e48`, `bd6f5ec`, `674d523`, `1056ca3`, `bf7134e`, `58073fb`, `1d3b611`, `19615d9`, `a7aa955`, `ae66f5b` — chuỗi `test(tds)`/`test(orm)`/`test(server)` xây các bộ kiểm độc lập của A.
- `7905f1c` docs(tds): ghi lại kết quả bàn giao (commit đang review).

Giữa các commit này có năm lần merge các commit chung của B/C/D (`cfb2230`, `8ba2160`, `2c7ecf6`, `d829c87`, `9e025f3`) để A có thể dùng compiler/PG mới nhất khi viết kiểm trên dây thật.

## Luồng dữ liệu luồng A

Trọng tâm của A98 là framing TDS cho format 8, không phải phân giải SQL. `fc33af0` (feat(server)) nối `BlockPlan`/`SelectBlock` (từ `posql-core/src/blocks.rs`, do B/D đưa vào) tới bộ ghi COLMETADATA/ROW: mỗi `OutputOrigin::Block{ordinal}` ở tầng catalog trở thành một cột theo **vị trí tuyệt đối**, không theo tên — nhất quán với ghi chú ở đầu `blocks.rs`: "Derived fields refer to a child block's exported ordinal, never its label." A kiểm đúng điều này ở `bd6f5ec` (so nhãn trùng, BITN nullable và số đếm cuối theo byte) và `97de034` (so wire, bind, vai trò slot đã phân giải, hàng theo stream cho cả G9.8 lẫn SQL-98).

`9eb1e48`/`ae66f5b` thêm phần khó nhất của A98: huỷ giữa nhóm khi một collection (ví dụ Orders của một Customer) đang truyền dở. TDS không có DONE cho từng nhóm con, chỉ có DONE_COUNT/DONE_ATTN ở cuối toàn bộ rowset, nên A phải:
1. Đếm hàng đã gửi cho nhóm hiện tại dựa trên khoá cha (parent key) đã thấy, không dựa vào ACK tầng ứng dụng.
2. Khi nhận SIGTERM/ATTN giữa chừng, đảm bảo nhóm đang dở hoặc được gửi trọn vẹn hoặc bị cắt đúng tại biên nhóm (không bao giờ cắt giữa các hàng con của cùng một cha) — A98.5 trong `docs/streams/a-tds.md` mô tả: "SIGTERM riêng cho phép trả đủ nhóm rồi thoát."

`674d523`/`1056ca3` kiểm R58/R59 — khối scalar `TOP(1)`/`COUNT(*)` tương quan (từ `scalar.rs` của B, xem review `g98/b-compiler`) khi phát lại qua RPC và SQLBatch với thứ tự khai báo tham số bị đảo ngược.

## Rủi ro và giới hạn còn lại

1. **Quan sát qua `orm_lab.rs` vẫn chỉ bật khi biên dịch `catalog-lab`.** Đúng như G9.6/G9.7, cơ chế đối chiếu byte-for-byte giữa SQL đã giải mã và lệnh EF thật (`a7aa955`) không chạy trong binary Release mặc định — nếu CI không luôn build và chạy biến thể `--all-features`, một hồi quy ở tầng catalog-lab có thể không bị phát hiện cho tới khi D chạy lại thủ công trên bản ghép. Đã kiểm thấy cả hai biến thể (`--locked` mặc định và `--all-features`) đều có mặt trong CI của repo, nhưng đáng ghi lại vì danh sách công việc A98.1–5 không nói rõ tần suất chạy variant có feature.
2. **`ae66f5b` dựa vào việc đọc byte TLS thô ở tầng ứng dụng để suy luận có đúng một DONE với cờ ATTN** — cách tiếp cận đúng nhưng mong manh nếu thư viện Tedious đổi cách ghép gói theo version mới; không có kiểm độc lập nào ở phía posql-server tự xác nhận số cờ ATTN gửi đi khớp số "hủy" mà client quan sát được (chỉ xác nhận từ phía client). Đây không phải lỗi, nhưng là một giả định một chiều đáng theo dõi khi nâng cấp driver.
3. Không có vấn đề đúng/sai cụ thể nào được tìm thấy trong phần code thuộc luồng A của kỳ này.

## Đã chạy kiểm để xác minh

Dùng worktree riêng (`/tmp/g98verify/wt-a-tds`) với `CARGO_TARGET_DIR` cô lập hoàn toàn khỏi các worktree khác, theo đúng bài học rút ra từ sự cố đếm sai test ở G9.7 (chia sẻ target dir giữa các worktree của cùng crate gây cache lẫn lộn và cho số liệu sai).

```
cargo test --locked --workspace        → 371 passed; 0 failed (tổng bảy crate)
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch, không cảnh báo
cargo fmt --all --check                 → sạch
```

Không có file `docs/g9.8/*.rs`/`*.sh` riêng cho nhánh A (các probe `preflight.rs`/`origins.rs` nằm trên `plan/g9.8` và trên `g98/integration`, đã verify ở review tương ứng).

## Kết luận

Luồng A tập trung đúng phạm vi: framing wire format 8, huỷ/ATTN đúng biên nhóm, và kiểm byte-for-byte giữa SQL giải mã với lệnh EF thật. Không thấy lỗi đúng/sai nghiêm trọng. Hai điểm ở trên là lưu ý theo dõi, không chặn.
