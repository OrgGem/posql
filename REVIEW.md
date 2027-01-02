<!-- posql-review: source-branch=g99/integration reviewed-commit=ed4d5373934ca8faa05f862a6027c42cc7270921 updated=2027-01-02T07:11:28Z -->

# Review `g99/integration` (G9.9 — biểu thức ngày và số tiền)

## Nền và cách nhánh này ghép

Giống mọi milestone từ G9.7, `g99/integration` chứa đầy đủ bốn đầu nhánh A/B/C/D (`plan/g9.9`, `g99/a-tds`, `g99/b-compiler`, `g99/c-postgres`, `g99/d-integration` đều là tổ tiên thật — đã xác nhận bằng `git merge-base --is-ancestor`). Ứng viên sạch cuối cùng là `4d7da84`, sau hai commit tài liệu (`8bc078a` rồi `ed4d537` — commit đang review ở đây) ghi lại kết quả S6.

## Ghép và xử lý phản hồi xuyên suốt bốn luồng

`docs/status.md@8bc078a` ("Xử lý phản hồi") trích dẫn chính xác review kế hoạch của tôi (`1207e5f`, khớp `plan/g9.9@8a3941d`) và mô tả đúng cách khoảng trống R72 được làm rõ: "phép cộng ở WHERE và phép trừ ở SELECT độc lập... từ chối trừ (13,2) cho (12,2)" — khớp hoàn toàn với những gì tôi tự xác minh ở các review `g99/b-compiler` (`661f834`) và `g99/c-postgres` (`b273418`): test `reject(&R72...replace("l.LineTotal-p.Price", "(p.Price+p.Price)-l.LineTotal"))` trong `computed_tests.rs` xác nhận phép tổng hợp ba toán hạng bị từ chối tường minh, không phải bị bỏ sót.

Tài liệu cũng ghi rõ ba lỗi tìm được qua kiểm chéo B/C **trước khi ghép**, mỗi lỗi đúng một commit sửa: `bdb57e6` (D — thêm cờ `RelationPlan.expression_read`), `0bf882b` (C — bắt buộc cờ khớp với sự tồn tại thật của `ReadProof`), `1d870d3` (B — sửa COALESCE hợp lệ bị định tuyến sai và cột trong ngoặc bị phân giải sai), và `691387e` (D — mở COMPOSE-99 lên 57 lượt để tái hiện cả bốn hiện tượng trên schema đã đổi tên). Tôi đã tự đọc và xác nhận cả bốn commit này ở các review riêng của B/C/D; ở đây chỉ xác nhận thêm rằng bản ghép trích dẫn đúng và nhất quán với những gì tôi tìm thấy độc lập.

## Kết quả tích hợp

Theo `docs/g9.9/results.md@4d7da84` (trích qua `ed4d537`): cả ba client đọc đúng **72 nghiệp vụ, 216 cặp mã/client, 876/876 lượt đọc**, 16 CTE, 24 quy trình, 24 lượt T99, **REG-99 đạt 51/53** — hai bước còn mở là LOAD-01 `default` (1/9 lượt vượt 10ms p95, CI đạt 9/9) và đối chứng `quick` (không tính điểm, dừng ở ca 20/32 hai lần, ghi nhận khác biệt kế hoạch truy vấn Sort giữa G7 và ứng viên nhưng **chưa kết luận nguyên nhân**) — tiếp nối đúng kỷ luật minh bạch đã thấy ở REG-97 (51/53) và REG-98 (52/53).

**Tôi tự chạy độc lập `docs/g9.9/verify.py` cả hai chế độ:**

```
python3 -B docs/g9.9/verify.py --evidence-only   → exit 0
python3 -B docs/g9.9/verify.py                    → exit 1, in "REG-99 remains open for default, quick"
```

Khớp chính xác: output in ra `Rust default, all features and Python [418, 424, 91] REG-99 51 of 53`.

## Độc lập xác minh không cần `dotnet`

`docs/g9.9/inputs.sha256` khớp hash thực tế của năm file đầu vào đã commit. Không có `docs/g9.9/preflight.rs` mới cho v9 (file hiện có vẫn là baseline v8 cũ), nên tôi tự viết một harness nhỏ liên kết trực tiếp với `posql-catalog`/`posql-compiler` build `--offline --locked` từ chính nhánh này, nạp toàn bộ `docs/g9.9/commands.jsonl` (40 lệnh R63–R72) vào catalog `lab-v9.toml` thật qua `compile_catalog_typed`:

```
40/40 compiled with v9
```

Khớp chính xác "Mỗi client đã chạy đúng 40/40 lệnh bổ sung so với 4/40 trên v8" đã công bố.

## Rủi ro và giới hạn còn lại

1. **Hai bước REG-99 còn mở, không bị ép qua** — đã nêu chi tiết ở review `g99/d-integration`. Đáng chú ý: `quick` không tái hiện được trong lần chẩn đoán tĩnh riêng, và tài liệu tự thừa nhận "chưa đủ để quy lỗi hoặc tuyên bố cải thiện tốc độ" — đúng kỷ luật không lạm dụng benchmark để kết luận sớm.
2. **A1 (job CI `rust-all-features`) vẫn chưa có bằng chứng chạy thật trên GitHub Actions** — chỉ qua `actionlint`, như đã nêu ở review `g99/a-tds`. Cần D xác nhận khi năm nhánh code thực sự push lên GitHub.
3. Không tìm thấy lỗi đúng/sai mới ở tầng tích hợp ngoài những gì đã nêu riêng ở bốn review A/B/C/D.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g99verify/wt-integration`, `CARGO_TARGET_DIR` cô lập hoàn toàn khỏi bốn worktree A/B/C/D khác.

```
cargo test --locked --workspace        → 418 passed; 0 failed
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

418 khớp chính xác con số `verify.py` tự báo cáo ("Rust default...418"), và cũng là tổng cao nhất trong năm nhánh (401/405/410/409/418) — đúng kỳ vọng cho bản ghép đã nhận đủ commit của cả bốn luồng.

## Kết luận

G9.9 ghép thành công bốn luồng, mở đúng 36 nghiệp vụ mới (R64–72) mà không phá vỡ bất kỳ hành vi v1–8 nào. Khoảng trống precision tôi nêu ở review kế hoạch đã được làm rõ và đóng bằng test từ chối tường minh ở cả ba lớp (Rust nội bộ của B, kiểm chứng của C, và kiểm tích hợp trên schema đổi tên của D). Ba lỗi xác minh thật sự được tìm và sửa qua kiểm chéo B/C trước khi ghép, mỗi lỗi có commit và test hồi quy riêng. REG-99 còn mở đúng hai bước, được ghi lại minh bạch thay vì ép qua. Không có lỗi đúng/sai nào được tìm thấy ở tầng tích hợp.
