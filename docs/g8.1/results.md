# G8.1 · Chốt kiểm thử chức năng, hoãn đợt 207 đường

**Kết luận ngày 25-12-2026.** Kiểm xong 53/53 bước hồi quy, chức năng và chẩn đoán trên bản Rust `44854f07dbeec45c578963f447be90aae2b1e4a6`. Bộ kiểm `seal` và lần kiểm độc lập từ các tệp đã lưu xác nhận khối chức năng cho 15 mã. [Kế hoạch G9](../g9.md) ưu tiên truy vấn do ứng dụng sinh ra. Chưa có điểm REG-08, LOAD-08 hoặc PERF-08 trên bản sửa. PROOF-81 còn thiếu lượt chấm đầy đủ. Giữ mốc G7 `f31d5a7` trong lab. [Staging](../g4/acceptance.md) mở 0/11, chờ Q-01, Q-03 và Q-04.

[Kế hoạch đã đẩy](https://github.com/OrgGem/posql/tree/plan/g8.1) · [Bản review đã đẩy](https://github.com/OrgGem/posql/tree/review/g8.1-performance) · [Bàn giao từng luồng](../status.md#bàn-giao-g81) · [Thử ứng dụng G9](../g9/baseline.md)

## Danh tính và thay đổi

| Mốc | Công dụng |
|---|---|
| `d601ffd` | Khóa [19 tiêu chí](acceptance.md), sau G8 tại `eaa4db2` |
| `6655f71` | [Bản review trước hai góp ý](../evidence/g8.1/6655f71/lab-20261225/manifest.json). 53 bước, 118 test Rust mặc định và 70 test Python. Lần dựng image từ nguồn bị thiếu dung lượng đã được chạy lại trên cùng SHA. [Giữ cả hai lần](../evidence/g8.1/6655f71/lab-20261225/checks.log) |
| `8efdb31` | LOGIN7 bị chính sách tạm dừng từ chối chỉ tăng `posql_login_cooldown_rejected_total`, kể cả kiểm lại khi sắp cấp chỗ phiên. Không cộng vào `posql_login_failures_total` |
| `31ded9d`, `b0cd036` | Phân biệt phản hồi từ chối đã gửi với lỗi truyền. Đếm `posql_session_io_errors_total` một lần khi tác vụ phiên kết thúc vì lỗi I/O bất ngờ. Kiểm chờ đọc 60 giây, gói dở, lỗi ghi, EOF sạch và dừng theo yêu cầu |
| `3ba9d3e`, `44854f0` | Tích hợp kiểm đếm, cập nhật [quy tắc đọc số liệu](operations.md), định dạng test. [Bản khóa cho hồi quy](../evidence/g8.1/44854f0/lab-20261225/manifest.json). Hai góp ý được xử lý cục bộ sau mốc review trên GitHub |

## Bằng chứng theo nhóm

Bộ kiểm [g81_checks.py](../../tests/g81_checks.py) chạy từ cây mã sạch. Đối chiếu [53 lệnh và thời gian](../evidence/g8.1/44854f0/lab-20261225/checks.log) với [danh sách test và băm log](../evidence/g8.1/44854f0/lab-20261225/functional/coverage.json). Log thô ở ngoài kho. Nhiều ca dùng chung một máy chủ tạm nên tệp thực gom theo bộ chạy, thay vì một bản sao cho mỗi mã.

| Mã được kiểm | Kết quả và nơi tra |
|---|---|
| ORD-08 | 10 mẫu [compiler](../evidence/g8.1/44854f0/lab-20261225/plans/compiler-sql.json) và 5 mẫu [PG trực tiếp](../evidence/g8.1/44854f0/lab-20261225/plans/direct-sql.json). So với [10 mẫu G8](../evidence/g8.1/b5d0933/compiler-sql.json), chỉ `large` đổi SQL từ 103 sang 114 byte. Bộ Rust kiểm riêng TOP hằng và thiếu TOP |
| DATA-08, PLAN-08 | [Customers](../evidence/g8.1/44854f0/lab-20261225/plans/customers.json), [Sales L](../evidence/g8.1/44854f0/lab-20261225/plans/sales-l.json), quyền, OID và dùng lại statement. [Một triệu đơn](../evidence/g8.1/44854f0/lab-20261225/plans/million-after.json) có bốn trang, 2.512 dòng và 2.000 mã đơn phân biệt. Không Sort ở cả bốn trang ứng viên. [Kiểm thêm sau làm nóng](../evidence/g8.1/44854f0/lab-20261225/plans/warm.json) |
| ADM-08, PEER-08, LIFE-08 | [Từng hồ sơ](../evidence/g8.1/44854f0/lab-20261225/functional/lab.json) kiểm ngân sách bắt tay và phiên, nguồn TCP, hạn PRELOGIN, 50002 khi hết phiên và dọn kết nối. Ca đua và thời gian mô phỏng ghi trong coverage |
| COMPAT-08, CAN-08 | 17 ca smoke, G4, [G5](../evidence/g8.1/44854f0/lab-20261225/legacy/g5-lab.json), [22 lệnh từ chối G6](../evidence/g8.1/44854f0/lab-20261225/legacy/lab.json), [24 lệnh từ chối G7, hai phiên và hủy](../evidence/g8.1/44854f0/lab-20261225/lab.json). Bốn ca nghẽn và năm ca hủy G7 đúng hạn |
| OPS-08, TLS-81 | fmt, Clippy, 122 test Rust mặc định, 8 ca Rust chạy riêng ở bước đã ghi, doc test, 70 test Python, actionlint, SqlClient và PG 17.12. Xác minh [TLS của binary](../evidence/g8.1/44854f0/lab-20261225/functional/tls.json), image dựng từ nguồn và image dựng cục bộ, mỗi image qua cả hai hồ sơ. LOAD-01 [mặc định](../evidence/g8.1/44854f0/lab-20261225/legacy/load-default.json) và [CI](../evidence/g8.1/44854f0/lab-20261225/legacy/load-ci.json) mỗi bộ 9 lượt không lỗi, không vượt ngưỡng |
| BACK-08 | Quay lại G7, đọc lại 2.501 hàng Customers và 2.502 hàng Sales. Sau mỗi ca còn 0 phiên và 0 khóa thử. [NOCOUNT trên phiên phục hồi](../evidence/g8.1/44854f0/lab-20261225/back/nocount.json) |
| LOG-81, FAIR-81, AUTH-81 | [Bộ ghi hữu hạn](../evidence/g8.1/44854f0/lab-20261225/functional/log.json) không rơi sự kiện trong ca chẩn đoán, I/O phiên sạch bằng 0. Kiểm đơn vị có nơi nhận chậm, chỗ dự trữ cuối cùng, 10/10 lượt nguồn mới trong mô hình và cửa sổ 60 giây qua đăng nhập hợp lệ |
| LIMIT-81 | [5 triệu Customers](../evidence/g8.1/44854f0/lab-20261225/plans/limits.json). Trần đầu ra PG khác với số hàng quét. [Giao dịch](../evidence/g8.1/44854f0/lab-20261225/plans/overflow.json) và [SqlClient](../evidence/g8.1/44854f0/lab-20261225/plans/overflow-client.json) xác nhận vừa đủ 1.000 thì thành công, vượt trần trả 50002 sau 1.000 hàng, rollback, đóng phiên và giữ mốc trang |

**Một số số liệu trên bản sửa**

| Hồ sơ | Hạn PRELOGIN quan sát (ms) | Đọc xong sau quay lui (ms) | Rút phiên xong (ms) | Sự kiện đã ghi trong ca chẩn đoán | Lỗi I/O phiên sạch |
|---|---:|---:|---:|---:|---:|
| Customers | 3.002,6 | 464,5 | 480,5 | 8/8 | 0 |
| Sales | 3.006,7 | 414,7 | 451,2 | 8/8 | 0 |

- Khi kiểm NOCOUNT ở trạng thái mặc định, ON và OFF trên cùng phiên G7 đã phục hồi, số hàng báo trong DONEINPROC lần lượt là 256, 0 và 256. Cả ba lượt đều nhận đủ 256 hàng dữ liệu.
- Trong 22 giao dịch TLS kiểm giới hạn có 8 COMMIT và 14 ROLLBACK. Trên 5 triệu khách hàng, truy vấn không TOP và truy vấn sắp theo Id giảm số hàng ở nút gốc của kế hoạch từ 5 triệu xuống 1.001. Với SortKey, PG vẫn quét toàn bộ bảng. Cần tách số hàng gửi qua kết nối khỏi lượng xử lý trong PG.
- Bốn ca nghẽn dòng của G7 dọn xong sau 100,1–109,6 ms. Bốn ca hủy dùng TLS hợp lệ chậm nhất 164,2 ms. Ca thử sai CA mất 4.991,2 ms, dưới hạn 7 giây riêng.
- Ba bộ chẩn đoán có 8, 6 và 6 lượt. Ghi thời gian từng tầng, không chấm tốc độ. Mọi lượt đều còn 0 phiên sau khi dọn. Hai bộ so G7 với G8 và G8 với bản sửa dùng TLS xác minh PG. Bộ lịch sử giữ thiết lập cũ.

**Điểm theo dõi.** Ở kịch bản lịch sử BACK-05, tính từ SIGTERM tới lúc đã đọc lại bằng G4 và dọn sạch mất 8,511 giây trên `44854f0` so với 8,432 giây trên `6655f71`. Cả hai còn trong hạn riêng 10 giây của [BACK-05](../../tests/g5_lab.py). Đây là thời gian toàn bộ quy trình, khác với việc kiểm 0 kết nối sau khi dọn. Hai mẫu chưa đủ kết luận hồi quy.

## Phần chấm điểm đang hoãn

| Mã trên `44854f0` | Trạng thái |
|---|---|
| REG-08 | Chưa chạy lịch 69 đường |
| LOAD-08 | Chưa chạy lịch 24 đường |
| PERF-08 | Chưa chạy lịch 114 đường. Kết quả chẩn đoán ngắn không có giá trị thay điểm |
| PROOF-81 | Có bằng chứng chức năng, thiếu 207 đường và kết quả tính lại đầy đủ 19 mã |

Hai lượt [sàng lọc](performance.md) trước khi sửa số liệu đều hoàn thành 30 đường gồm 12 hiệu chuẩn và 9 cặp so sánh. Customers đạt 3/3 và Sales đạt 5/6. Cùng một trường hợp Sales L, 256 hàng, một phiên vượt ngưỡng R ≤ 1,10. T là tỷ lệ thông lượng, yêu cầu T ≥ 0,90.

| So với G7 | Cặp | p95 G7 → ứng viên (ms) | R | T |
|---|---:|---:|---:|---:|
| [G8 `b5d0933`](../evidence/g8.1/6655f71/lab-20261225/diagnosis/g8/sales/result.json) | 3 | 36,126 → 45,410 | 1,2570 | 1,0517 |
| [G8.1 `6655f71`](../evidence/g8.1/6655f71/lab-20261225/diagnosis/g81/sales/result.json) | 1 | 32,218 → 52,099 | 1,6171 | 0,9714 |

Bộ sàng lọc chạy từ `d0eda5e` với cùng mã băm DLL, G7 và ứng viên xác định bằng mã băm binary trong manifest. Các lượt hợp lệ cùng dùng CPU 0–2 cho PG và gateway. Giữ riêng bốn lần dừng sau sáu đường hiệu chuẩn vì G7/G7 không ổn định trong `diagnosis/aborted-before` và `diagnosis/{g8,g81}/interrupted`. Không quy nguyên nhân cho CPU, PG hay TLS từ các tỷ lệ này. Kết quả cũ không chuyển sang `44854f0`. Đã hoãn sàng lọc mới cùng lịch chính thức.

## Kiểm lại mà không đo tải

Từ checkout chứa hồ sơ và cùng mã công cụ với `44854f0`, kiểm mã băm, đối chiếu nghiệp vụ và định danh image. Lệnh chỉ đọc các tệp. Để chạy lại từ đầu, theo [hướng dẫn lab](runbook.md). Khi tiếp tục chấm, khóa lại ứng viên, xác minh sàng lọc và chạy đủ lịch trên cùng SHA. Bất kỳ thay đổi mã nào đều cần một hồ sơ tương ứng.

```bash
PYTHONPATH=tests python3 - docs/evidence/g8.1/44854f0/lab-20261225 <<'PY'
from pathlib import Path
import sys
import g81_verify as v
root = Path(sys.argv[1])
lock = v.read(root, "manifest.json")
assert lock["criteria"] == v.CRITERIA and lock["pg_digest"] == v.g7_pg.PG_DIGEST
assert lock["tools"] == v.tool_hashes() and lock["evidence"] == v.lab_files(root)
assert v.check_functional(root, lock) == lock["images"]
print("PASS",lock["revision"],len(lock["evidence"]),"verified artifacts")
PY
```

Với hồ sơ lịch sử `6655f71` cần dùng đúng phiên bản công cụ cũ. Đã kiểm lại từ bản sao với `check_functional` và `check_screen`, gồm cả cặp vượt ngưỡng, không chạy bộ chấm 207 đường.
