<!-- posql-review: source-branch=g99/a-tds reviewed-commit=0fae1834cc543fc33d0b2f628ee63d1e2cf896f6 updated=2027-01-02T07:11:28Z -->

# Review `g99/a-tds` (G9.9 — biểu thức ngày và số tiền)

## Nền và cách nhánh này ghép

`g99/a-tds` tách từ `plan/g9.9@8a3941d`. Giống mọi milestone từ G9.7, bốn nhánh triển khai (A/B/C/D) cross-merge liên tục — không ai là tổ tiên thật của ai (`git merge-base --is-ancestor` thất bại theo mọi chiều giữa bốn nhánh). Commit riêng của A (sau khi loại các merge commit nhận từ B/C/D):

- `a7ed3fb` mở đường format 9 qua bind có kiểu và bộ giải mã scalar v3.
- `e28847d`, `44eb8cf`, `a76cd5a`, `f8eac1f`, `3c30fca` — chuỗi kiểm RPC, đối chiếu vector scalar, reload và hủy trên dây thật.
- `0fae183` docs(g99): commit đang review.

## Luồng dữ liệu luồng A

A99 tập trung vào hai việc: (1) phát lại đúng byte COLMETADATA/ROW cho các cột tính mới (ngày, decimal) qua RPC/SQLBatch, và (2) quan sát ACK sau flush khi hủy giữa chừng, tiếp nối trực tiếp điểm A2 còn mở từ review G9.8.

**Xác nhận rủi ro số rộng đã dự đoán ở ADR 0015 xảy ra đúng như lường trước.** R68 cố ý chọn sản phẩm đạt hệ số `999999999998000000000001` (scale 4) để kiểm byte chính xác; A ghi nhận **Tedious 18.6.1 qua kiểu `Number` của JavaScript trả sai** (`99999999999800000512.0000` thay vì `99999999999800000000.0001` đúng), trong khi PostgreSQL, byte TDS thô và decimal .NET đều giữ đúng. A không dùng giá trị Tedious báo cáo làm đối chứng — `tests/clients/orm/tedious/life99.mjs` đọc hệ số bằng `BigInt` trực tiếp từ byte thay vì qua API số của driver. Đây là bằng chứng cụ thể rằng cảnh báo "Không dùng `Number` của Tedious làm chuẩn số rộng" trong ADR 0015 không phải phòng xa viển vông — nó đã thật sự xảy ra và được xử lý đúng cách (đọc byte thô, không tin driver).

**A1/A2 từ review G9.8 đã xử lý nhưng A1 chưa có bằng chứng CI thật.** `f8eac1f` thêm job `rust-all-features` vào `.github/workflows/gateway.yml`, qua `actionlint 1.7.9`, nhưng tài liệu tự ghi "Chưa có kết quả GitHub Actions cho nhánh này" — tức job mới chưa từng thực sự chạy trên GitHub, chỉ mới qua lint cú pháp. A2 (tách sự kiện đã flush khỏi yêu cầu hủy PG) có bằng chứng mạnh hơn: 8 ACK trên mỗi binary khi test, đúng 8 sự kiện ghép theo phiên/yêu cầu ở binary lab, 0 sự kiện ở binary thường (không rò log nhạy cảm sang Release).

## Rủi ro và giới hạn còn lại

1. **Job CI mới (`rust-all-features`) chưa có lần chạy thật nào được xác nhận** — chỉ qua `actionlint` (kiểm cú pháp YAML), không phải bằng chứng job thực thi thành công trên GitHub Actions. Nên coi A1 là "đã thêm, chưa xác nhận chạy được" cho tới khi D đối chiếu trạng thái CI thực tế ở bước REG-99 (đúng như tài liệu tự ghi sẽ làm).
2. **Không tìm thấy lỗi đúng/sai mới trong phần code thuộc luồng A kỳ này.** Cách A xử lý rủi ro số rộng (đọc byte thô thay vì tin driver) là một thực hành tốt đáng ghi nhận, không phải một rủi ro.

## Đã chạy kiểm để xác minh

Worktree riêng `/tmp/g99verify/wt-a-tds`, `CARGO_TARGET_DIR` cô lập hoàn toàn khỏi các worktree khác.

```
cargo test --locked --workspace        → 401 passed; 0 failed (bảy crate)
cargo clippy --locked --workspace --all-targets -- -D warnings → sạch
cargo fmt --all --check                 → sạch
```

Độc lập biên dịch và chạy một harness nhỏ (`compile_catalog_typed` liên kết trực tiếp với `posql-catalog`/`posql-compiler` đã build `--offline --locked`) nạp `docs/g9.9/commands.jsonl` (hash khớp `inputs.sha256`) vào catalog `lab-v9.toml` thật: **40/40 lệnh biên dịch thành công với v9**, khớp đúng số liệu công bố ("Mỗi client đã chạy đúng 40/40 lệnh bổ sung so với 4/40 trên v8").

## Kết luận

Luồng A xử lý đúng phạm vi: phát lại byte chính xác cho các kiểu mới, phát hiện và xử lý đúng rủi ro số rộng của Tedious đã lường trước từ kế hoạch, và đóng cả hai điểm còn treo từ review G9.8. Một điểm cần D xác nhận thêm: job CI mới chưa có lần chạy thật trên GitHub Actions.
