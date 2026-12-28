<!-- posql-review: source-branch=g96/integration reviewed-commit=4d6ab34b71041737d5d5320b342c854b5b8d3ee8 updated=2026-12-28T12:14:23Z -->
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

## Cập nhật 28-12-2026 · tới commit `4d6ab34`

Từ lượt trước đến nay, milestone đi từ "mới tới mức kiểm mã sau khi ghép" lên **bàn giao chức năng đầy đủ**: bốn commit riêng từng luồng (`ce9d7a5`, `bfc4999`+`88b0e7e`, `e515155`, `d21bbad` — mỗi commit xử lý trực tiếp góp ý tôi nêu ở bốn review nhánh, xem chi tiết ở từng review riêng) rồi một commit bàn giao cuối `4d6ab34` ("publish functional matrix, lab handoffs and replayable BENCH-96 evidence for `b33ee2c`") thêm 273 file, gần 490 nghìn dòng (chủ yếu JSON bằng chứng), gồm `docs/g9.6/results.md`, `runbook.md`, `comparisons.md` và một bộ `docs/evidence/g9/b33ee2c/g9.6/**`.

**`docs/g9.6/results.md` công bố**: 516/516 lần đọc chính + 16/16 CTE đạt trên bảy bảng, ba client (EF Core/Dapper/Tedious), từng mã R01–R42 có bảng số hàng theo biến thể. **BENCH-96 "đủ lịch, chưa đạt hiệu năng"** — 937 lượt, 12 hồ sơ, nhưng S6 chỉ 1/55 ô ổn định, 47 ô chưa kết luận do nhiễu A/A, và **một cảnh báo thật chưa giải thích**: R36 (LEFT JOIN Customers/Orders) trên Tedious một phiên cỡ L — p95 tăng 30,8%, thông lượng giảm 17,0% giữa S2 và S6, cùng dữ liệu, cùng kế hoạch PG theo chẩn đoán kèm theo. Nhóm không gộp cảnh báo này vào "ổn định", không nới ngưỡng, và liệt kê rõ ai kiểm phần nào (C: kế hoạch/chờ PG, B: SQL/slot, A: mốc client so mốc gateway, D: lặp lại trên máy ít nhiễu) — đúng kỷ luật BENCH-9X đã nhất quán từ G9.4.

**Tự kiểm lại, không chỉ đọc báo cáo.** Chạy đúng hai lệnh `docs/g9.6/runbook.md#kiểm-ngoại-tuyến` chỉ định (không cần Docker/PG/gateway đang chạy) trên một worktree sạch tại `4d6ab34`:

```
python3 -B docs/g9.6/verify.py
cargo build --locked --offline --release -p posql-bench
python3 -B docs/g9.6/verify.py --bench target/release/posql-bench
```

Cả hai lần chạy đều cho:
```
PASS Rust 325 default / 326 all features, 13 fixtures, Python 70, 53 checks
PASS G9.6 application gates, 516 reads + 16 CTE, images x 6, S0–S6, PG and TLS
PASS BENCH-96 evidence replay 937 runs, 2148915 commands
S6 {'inconclusive': 47, 'initial': 6, 'warning': 1, 'stable': 1} open
```

Khớp **chính xác** từng con số `results.md` công bố (325/326 test, 937 lượt, 2.148.915 lệnh, và đúng cấu trúc "1 ổn định/47 nhiễu/1 cảnh báo/6 trùng hash" ở S6) — không phải tôi tự dựng lại toàn bộ phép đo PG (không có Docker trong môi trường review), mà là chạy chính script xác minh evidence mà nhóm công bố, trên dữ liệu `docs/evidence/g9/b33ee2c/g9.6/**` họ đã commit — xác nhận bộ bằng chứng tự nhất quán (hash, tổng số, cấu trúc) đúng như tài liệu mô tả, không chỉ tin lời công bố.

**Minh bạch về sự cố Git tiếp tục được giữ nguyên, không bị pha loãng khi bàn giao**: `results.md` nhắc lại "Chưa xác định nguyên nhân mất đối tượng Git `150bd79`... Không khẳng định phục dựng trùng byte", còn liệt kê thêm ba sự cố vận hành trong lúc chạy lại (cache Cargo thiếu `PageSpec` gây lỗi biên dịch ở lần thử S6 đầu, hai lần BuildKit không phân giải được registry, và cách cố định hash DLL .NET giữa các cặp so sánh) — đúng tinh thần ghi "các lần thử và nguồn gốc dữ liệu" thay vì chỉ trình bày con số cuối cùng sạch sẽ. `manifest.json` của bản ghép này liệt kê chính xác cả sáu SHA review (`a-tds`, `b-compiler`, `c-postgres`, `d-integration`, `integration`, `plan/g9.6`) mà tôi đã push, xác nhận khép kín quy trình đọc-xử lý-bàn giao cho toàn bộ milestone G9.6.

Không có vấn đề chặn. Milestone đã đạt phần chức năng (516+16), còn BENCH-96 đang dừng đúng chỗ nó nên dừng: "đủ lịch, chưa đạt hiệu năng", với một cảnh báo thật (R36) đang được điều tra có phương pháp chứ không bị gạt sang một bên.
