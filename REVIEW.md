<!-- posql-review: source-branch=g96/integration reviewed-commit=6fd1c0b569666f71fc99801cd05f53746743e490 updated=2026-12-28T01:17:11Z -->
# Review: `g96/integration`

**Commit đã review:** `6fd1c0b` · **So với:** `plan/g9.6` (`1d0960a`, nền kế hoạch đã chốt) và bốn nhánh `g96/a-tds` (`dbffbc6`), `g96/b-compiler` (`82e2762`), `g96/c-postgres` (`f3aee9e`), `g96/d-integration` (`948cfef`) đã review riêng.

## Phần thực sự thuộc về bản ghép: chỉ một commit

`git log g96/integration ^g96/a-tds ^g96/b-compiler ^g96/c-postgres ^g96/d-integration` (sau khi loại các commit merge thuần túy) chỉ còn đúng một commit nội dung: `6fd1c0b` — cập nhật `docs/status.md`. Toàn bộ phần code là hợp bốn nhánh A/B/C/D qua các lần `Merge branch '...' into g96/integration` xen kẽ, không có xung đột cần giải quyết thủ công (không thấy commit merge nào có nội dung ngoài merge). Review này do đó tập trung vào: (1) tính nhất quán toàn bản ghép qua kiểm thực (không chỉ tin từng luồng riêng lẻ), và (2) nội dung minh bạch quan trọng mà `6fd1c0b` ghi lại.

## Phát hiện quan trọng: `docs/status.md` tự công bố một sự cố mất dữ liệu Git và cách xử lý

Đoạn **"Kiểm lại trên mã phục hồi"** trong `6fd1c0b` viết: *"Sau khi Cloud kết nối lại, Git cục bộ thiếu các đối tượng của `150bd79` và GitHub không có SHA này. Nhóm dựng lại mã từ kế hoạch, nội dung tệp và các thay đổi còn lưu trong phiên. Các commit mới có SHA riêng, **chưa thể xác nhận bản sao trùng từng byte**."* Đây là lý do khớp với điều tôi quan sát được khi đọc commit message của cả bốn luồng ("restore", "recover", "hand off recovered...") — không phải chỉ cách đặt tên, mà là một sự cố thật: mất một phần lịch sử Git cục bộ, phải dựng lại từ kế hoạch + nội dung tệp còn giữ trong phiên làm việc, tạo ra SHA mới không đảm bảo trùng byte với lần làm trước đó. Nhóm tự nêu rõ giới hạn này thay vì che giấu — đáng ghi nhận. Vì các nhánh `g96/*` này là **nhánh mới hoàn toàn đối với tôi** (chưa có `review/g96/*` nào trước lượt quét này), không có marker SHA cũ nào bị "ghi đè lịch sử" theo nghĩa quy trình review (không áp dụng luật Bước 6 về rebase/force-push một nhánh đã review) — nhưng tôi vẫn nên đọc **mã hiện có như nó đang là**, không giả định liên tục với bất cứ nỗ lực nào trước đó, và lấy kết quả tự kiểm của tôi (không phải lời khai của nhóm) làm căn cứ tin cậy chính cho lượt review này.

## Tự kiểm lại đúng con số nhóm tự công bố, trên toàn bộ tính năng

`6fd1c0b` khẳng định: *"Trên bản ghép `596c0c8e`, Rust với mọi feature đạt 324 test, 13 test được đánh dấu bỏ qua. Fmt, Clippy với cảnh báo là lỗi... đều đạt."* Tôi chạy độc lập trên `6fd1c0b` (một commit sau `596c0c8e`, chỉ thêm dòng docs, không đổi code):

```
cargo test --locked --workspace --all-features
```

→ tổng cộng **324 passed, 13 ignored**, khớp **chính xác** từng số với tuyên bố trên (phân theo crate: 11+15+128+8+48+59+55=324 passed; 0+0+1+0+9+3+0=13 ignored). `cargo clippy --workspace --all-targets --all-features -- -D warnings` và `cargo fmt --all --check` đều sạch. Với feature mặc định (không `catalog-lab`): 323 passed (ít hơn 1 vì một test catalog-lab-only không chạy), cũng sạch clippy/fmt. Đây là xác nhận độc lập, không chỉ đọc lại lời nhóm tự báo cáo.

## Hai câu hỏi tôi nêu ở review kế hoạch đã được cả B và C đóng bằng test, không chỉ một bên

Đã ghi chi tiết ở review riêng từng nhánh, tóm lại ở đây vì đây là bằng chứng xuyên suốt cả bản ghép: B (`89aacd8`, *"cover reviewed dispatch boundaries... and nested EXISTS rejection"*) và C (`a52e752`, *"guard nested EXISTS at the PostgreSQL paging boundary **after plan review**"*) đều trực tiếp trả lời hai rủi ro tôi nêu trong review `plan/g9.6`: (1) ranh giới dispatch giữa lớp bọc DISTINCT (R40) và truy vấn lồng G9.5 cùng dùng dấu hiệu `(SELECT`; (2) EXISTS lồng hai tầng cộng phân trang. Cả hai team độc lập viết test cho cùng hai câu hỏi ở hai tầng khác nhau (B ở compiler, C ở verifier PG) — đúng kiến trúc phòng thủ nhiều lớp ("B chứng minh... C xác minh lại") chứ không phải một bên tự tin rồi bên kia không kiểm lại.

## Trạng thái milestone: mới tới mức kiểm mã sau khi ghép, chưa tới S1 theo lịch kế hoạch

Không có `docs/evidence/g9/<sha>/g9.6/` nào, không có `docs/g9.6/results.md`, và chính `docs/status.md` ghi "Chưa nghiệm thu chức năng hoặc hiệu năng" / "Còn phải kiểm: Chạy lại LAB-96... và tạo hồ sơ BENCH-96 mới". Không nên coi 324 test Rust pass là tương đương "516 + 16 ca nghiệm thu" của milestone — đó là test đơn vị/tích hợp nội bộ của bốn luồng, không phải phép đối chiếu ứng dụng thật qua TDS (`APP-96`) hay đo hiệu năng (`BENCH-96`), cả hai đều chưa chạy (xác nhận qua việc không có thư mục `docs/evidence/g9/6fd1c0b/` hay tương đương).

## Rủi ro / góp ý

1. Sự cố mất đối tượng Git ở `150bd79` không được giải thích nguyên nhân trong `docs/status.md` (chỉ nói "Sau khi Cloud kết nối lại") — không đủ dữ kiện để tôi phán đoán đây là lỗi hạ tầng hay thao tác, và không có ảnh hưởng tới quy tắc review (nhánh vẫn mới, vẫn đọc được đầy đủ), nhưng D nên ghi thêm nguyên nhân gốc nếu biết, để tránh lặp lại.
2. Vì chưa chắc "trùng byte" với nỗ lực trước, bất kỳ số liệu nào được dẫn từ "lần trước" (nếu có, không thấy trong các file đã đọc) không nên được dùng làm mốc so sánh cho BENCH-96 — `docs/status.md` đã tự nói đúng điều này ("Không nối số đo cũ"), chỉ nhắc lại để nhấn mạnh khi D chạy đo thật.

## Kết luận

Không có vấn đề chặn tiến độ. Bản ghép nhất quán, biên dịch sạch, 324/324 test (mọi feature) pass, khớp chính xác con số nhóm tự công bố qua kiểm độc lập. Sự cố mất lịch sử Git được nhóm tự công bố minh bạch và không ảnh hưởng tới khả năng đọc/kiểm mã hiện tại. Milestone còn ở giai đoạn đầu (chưa S1), còn thiếu APP-96/BENCH-96 thật — đúng như chính `docs/status.md` ghi nhận, không phải điều review này phát hiện thêm.
