<!-- posql-review: source-branch=g96/d-integration reviewed-commit=708978fb6a198d34ff10e6dd745d7d921db43ccd updated=2026-12-28T12:14:23Z -->
# Review: `g96/d-integration`

**Commit đã review:** `948cfef` · **So với:** `plan/g9.6` (`1d0960a`, nền kế hoạch đã chốt)

**Lưu ý về cách G9.6 tổ chức nhánh.** Cross-merge liên tục. `git log g96/d-integration ^plan/g9.6 ^g96/a-tds ^g96/b-compiler ^g96/c-postgres` còn lại 7 commit D thực sự (`948cfef`, `7822f83`, `80b603e`, `9369187`, `b90f382`, `a55bc69`) cộng một merge (`5797f17`). Nền dùng chung đầu tiên (`a509cda D96: restore typed root paging descriptors...`) là của D nhưng đã merge sớm sang mọi nhánh khác — review này đọc cả commit đó cùng các commit exclusive, theo file path (`crates/posql-bench/src/{workload,runner,postgres}.rs`, `tests/clients/orm/**`, `tests/performance/**`).

## Phạm vi: khung đo và ứng dụng thử, chưa chạy dữ liệu thật

42 file, 1581 dòng thêm. Không có `docs/evidence/g9/<sha>/g9.6/` nào được tạo (đã kiểm khi review `g96/a-tds` và `g96/integration`) — milestone đang ở S0–S1 theo `docs/g9.6.md#trình-tự-ghép`, chưa tới bước D ghép đủ bốn luồng hay chạy BENCH-96 thật. Nội dung D lần này là **hạ tầng** để làm việc đó: schema dữ liệu benchmark mới, client ứng dụng thử (EF/Dapper/Tedious), và các script đối chiếu PG độc lập.

## `workload.rs`: đúng thiết kế "schema có phiên bản" mà ADR yêu cầu

ADR 0012 viết: "Thêm record có phiên bản cho nhiều đối số thay vì trường `n` đơn." `crates/posql-bench/src/workload.rs::Case` giờ có ba trường tùy chọn `n: Option<i32>`, `args: Option<Vec<i32>>`, `by_scale: Option<BTreeMap<String, Vec<i32>>>` — khác hẳn G9.4/G9.5 vốn chỉ có `n` đơn. `spec(profile)` chọn đúng `SPEC96`/`SPEC95`/`SPEC` (cũ) dựa trên tiền tố `g96:`/`g95:` của tên profile, giữ nguyên đường đọc `g94.toml`/`g95.toml` cũ không đổi — khớp "Giữ đường cũ đọc lại 14 hồ sơ G9.4 và 17 hồ sơ G9.5 với cùng kết luận" của BENCH-96. `tests/performance/workloads/g96.toml` (70 dòng) định nghĩa đúng 4 profile (`control`/`quick`/`regression`/`full`) khớp các con số tôi đã xác minh độc lập ở review `plan/g9.6` (`đã compile và chạy preflight.rs`, khẳng định đúng `[16, 12, 21, 27, 30, 230, 601]` lượt theo S0–S6 và `cells[6] == 55`).

## `walk96.py`: WALK-96 dùng đúng một tham chiếu PG khóa giao dịch, không suy luận từ dữ liệu TDS

`whole()` mở `BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY`, `SET LOCAL ROLE posql_reader` (đúng vai trò đọc giới hạn của gateway, không dùng quyền admin để đọc dữ liệu tham chiếu — tránh việc tham chiếu "gian lận" bằng quyền cao hơn ứng dụng thật có), rồi `PREPARE`/`EXECUTE` câu SQL độc lập từ `recheck.READS` (chính là các câu tôi đã đọc ở `docs/g9.6/recheck.py` khi review kế hoạch), cuối cùng `ROLLBACK` — không để lại trạng thái. `walks()` lấy toàn bộ kết quả tham chiếu một lần, rồi tự cắt thành từng trang hai hàng (`rows[start:start+2]`), kiểm trang cuối rỗng (`require(not pages[-1]["rows"], ...)`) cho bảy mã R36–R41, cộng riêng một vòng lặp cho **R42 theo đúng ngữ nghĩa seek/keyset**: `cursor = rows[-1][:2]` lấy khóa hai cột cuối trang làm mốc cho trang sau, và `require(cursor == pair, "continuation key")` đối chiếu với `recheck.CURSORS` đã tính trước — đây là bằng chứng cụ thể nhất tôi thấy được rằng tính đúng đắn của R42 không chỉ được khẳng định bằng lời ("Không lặp hàng neo") mà có một phép thử tính lại mốc độc lập, không phụ thuộc gateway tính đúng mốc rồi so với chính nó.

## Rủi ro / góp ý

1. `walk96.py::whole()` dùng f-string nối trực tiếp `types`/`binds` (danh sách `"int"` và giá trị số) vào câu `PREPARE`/`EXECUTE` thay vì tham số hóa qua driver — vì `values` đã được `require(all(type(n) is int for n in values), ...)` ép kiểu `int` của Python trước khi nối chuỗi, rủi ro SQL injection thực tế gần như không có (không có đường nào đưa string tùy ý vào `values`), nhưng đây là test/lab harness nội bộ, không phải code gateway, nên mức rủi ro chấp nhận được — chỉ ghi chú vì nó khác phong cách tham số hóa `$1`/`$2` dùng ở mọi nơi khác trong repo.
2. Không thấy trong các commit exclusive của D một ca kiểm cho "dữ liệu đổi giữa hai lần đọc" (phần thứ hai của WALK-96: "Lặp riêng sau thao tác chèn/xóa bằng admin ở giữa hai request") — có thể nằm ở `tests/clients/orm/g96.py` (196 dòng, chưa đọc chi tiết trong lượt này) chứ không phải `walk96.py`; không khẳng định thiếu, chỉ chưa xác nhận được do giới hạn thời gian đọc.
3. `back96.py::snapshot` tái dùng `back95.snapshot` rồi nối thêm một đoạn SQL riêng (OID/constraint/quyền) thay vì viết lại từ đầu — giữ đúng kỷ luật "không copy giữa các mốc" bằng cách gọi hàm cũ, nhưng `hashlib.sha256((base + descriptor).encode())` nối chuỗi trực tiếp hai khối kết quả: nếu `base` (từ G9.5) không có ranh giới rõ ràng ở cuối, về lý thuyết hai cặp `(base, descriptor)` khác nhau có thể nối thành cùng một chuỗi (ví dụ đầu `descriptor` trùng phần đuôi `base` bị dịch chuyển) — rủi ro lý thuyết, không phải lỗi cụ thể đã thấy, vì `back94`/`back95` đã dùng cùng kiểu nối này an toàn qua ba mốc.

## Đã chạy kiểm để xác minh

Từ worktree sạch tại `948cfef`: `cargo test --locked --workspace` → tất cả pass (bao gồm `posql-compiler`: 106 — ít hơn nhánh khác vì D chưa nhận đủ `B96.5`, đúng với vị trí cross-merge của nó), `cargo clippy --workspace --all-targets -- -D warnings` sạch, `cargo fmt --all --check` sạch. Không chạy được `check_scales.py`/`recheck.py` (cần Docker `postgres:17-bookworm`, không kéo được trong môi trường review).

## Kết luận

Không có vấn đề chặn. Phần D xây đúng hạ tầng đo lường và đối chiếu theo thiết kế ADR, tái dùng framework cũ nhất quán thay vì viết lại, và WALK-96/R42 có phép thử tính lại mốc độc lập — không chỉ khẳng định bằng lời. Ba điểm ở "Rủi ro" là ghi chú nhỏ, không chặn tiến độ.

## Cập nhật 28-12-2026 · tới commit `708978f`

Một commit code (`d21bbad`) và bàn giao tiếp theo (`docs/streams/d-integration.md` dẫn đúng `https://github.com/OrgGem/posql/blob/0d1c4fb8.../REVIEW.md`, khớp SHA `0d1c4fb8` — chính là commit review tôi đã push cho `g96/d-integration`). Hai trong ba góp ý được xử lý trực tiếp:

1. **Góp ý 1 (f-string nối giá trị vào SQL trong `walk96.py::whole()`)**: dù tôi đánh giá rủi ro thực tế thấp, D vẫn siết chặt — thêm `require(values == fixed and ..., "unexpected walk prefix")` buộc `values` phải khớp **chính xác** một trong hai hằng số cố định (`recheck.CURSORS[0]` cho R42, `recheck.WALKS[code][0]` cho các mã khác) trước khi nối chuỗi, thay vì chỉ kiểm tra kiểu `int`. Thêm chú thích "Only closed fixture prefixes are allowed. No CLI strings reach EXECUTE."
2. **Góp ý 3 (nối chuỗi `base + descriptor` trong `back96.py::snapshot` không có ranh giới rõ)**: thay bằng `json.dumps([base, descriptor], separators=(",", ":"))` trước khi băm — đóng đúng khe hở lý thuyết tôi nêu về khả năng hai cặp khác nhau nối thành cùng chuỗi.
3. **Góp ý 2 (chưa thấy ca "dữ liệu đổi giữa hai lần đọc" trong các commit tôi đọc)**: bàn giao mới xác nhận đã có — "WALK đã đối chiếu thêm 18 lượt chèn/xóa giữa hai lần đọc" — nằm ở `tests/clients/orm/g96.py` như tôi đoán, không phải thiếu.

`workload.rs` thêm `valid_page()` — một allow-list tường minh ánh xạ (mã, đối số, số đơn theo cỡ) hợp lệ, từ chối sớm một thao tác/đối số không nhận ra trước khi spawn worker lab — một lớp phòng thủ bổ sung không nằm trong các góp ý trước nhưng cùng tinh thần.

Từ worktree sạch tại `708978f`: `cargo test --locked --workspace --all-features` khớp tổng toàn milestone; clippy/fmt sạch.

Không có vấn đề chặn. Cả ba góp ý trước đã được xử lý hoặc xác nhận đã có sẵn.
