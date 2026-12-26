<!-- posql-review: source-branch=g92/d-integration reviewed-commit=35758ae7bf0f824fea3aec2d633b25e1bc288cbc updated=2026-12-26T11:30:00Z -->
# Review: `g92/d-integration`

**Commit đã review:** `35758ae` · **So với:** `plan/g9.2` (`6c91e36`, nhánh cha thực sự)

## Phạm vi thay đổi

Ba commit: `4997017` (dùng chung), `24797d1` (bộ kiểm chính của luồng D) và `35758ae` (sửa 1 dòng, xem bên dưới). Đây là **luồng duy nhất không sửa crate Rust nào** — toàn bộ thay đổi nằm ở `tests/clients/orm/**` (Python điều phối container, C#/EF Core, Tedious/Node.js) và `docs/streams/d-integration.md`. Đúng vai trò đã phân công: D xác minh hành vi thật qua ba driver/ORM, không tự viết code sản phẩm.

## Code flow (kịch bản kiểm, không phải code chạy production)

```
reload.py: dựng PG + gateway thật trong container
    │  invalid()  — thử 8 catalog sai (role, id, physical, policy, rename, thiếu cột/bảng, cú pháp)
    │              + 1 ca "rejected" xảy ra đúng lúc có phiên khác giữ khóa bảng (barrier)
    │  publish()  — phiên "pause" (dừng ngay sau TLS, trước LOGIN7) phải nhận đúng bản MỚI
    │              khi resume; phiên "idle" bị đóng; phiên "active" đang đọc hoàn tất xong
    │              rồi mới đóng; SIGHUP gửi 4 lần liên tiếp chỉ tính 1 epoch (coalesce)
    │  drift()    — 6 kịch bản PG tự thay đổi ngầm (FK, quyền, collation, ghi gián tiếp)
    │              trong lúc gateway đang chạy → /ready phải chuyển 503, lệnh mới 50002
    │  interrupt()— ATTENTION và ngắt kết nối giữa lúc đang chờ khóa PG, biên int32
    │              (NULL, MIN, MAX, 1000 dòng vừa khít giới hạn, 1001 dòng tràn)
    ▼
g92.py / images.py: ma trận 18 tổ hợp × 3 client (LINQ/Dapper/Tedious) = 84 biến thể,
    │  chạy cả trên binary build thẳng và trên image Docker bất biến có mount catalog
    ▼
overlap92.py (ở nhánh ghép, không ở đây): proxy TCP chặn dòng byte TLS để quan sát
    phiên đang đọc dở xuyên qua một lần reload — xem review g92/integration
```

## Tính năng mới cụ thể

1. **`reload.py` (310 dòng, mới)** là bộ kiểm hành vi runtime phong phú nhất trong cả đợt G9.2: mô phỏng đúng các race đã thiết kế ở luồng A (phiên tạm dừng giữa TLS và LOGIN7 để bắt điểm "ghim generation trước khi mở PG", SIGHUP dồn dập để kiểm coalescing, barrier giữ khóa PG bằng một kết nối admin riêng để ép trạng thái "đang chờ khóa" tại đúng thời điểm muốn kiểm).
2. **`images.py` được refactor thành `image_gateway` context manager** dùng chung giữa `check_image` (G9.1 cũ) và `g92.py` (mới) — tránh lặp lại khối dựng container 20+ dòng, đúng nguyên tắc không nhân bản logic giữa hai bộ kiểm.
3. **EF Core `RelationalReads.cs`** (138 dòng mới) bổ sung các truy vấn LINQ cho R04–R06 (lọc tên, COUNT, JOIN) dùng interceptor bắt SQL thật sinh ra — khớp với cách `docs/g9.2/results.md` mô tả việc đối chiếu lệnh LINQ thực tế, không chỉ tin cậy kết quả hàng trả về.

## Phát hiện khi đọc code — một lỗi thật, đã được tự sửa trong 31 phút

Commit đầu (`24797d1`, 04:28:50 UTC) thêm vào `tests/clients/orm/g92.py` dòng:
```python
get_health(cid, service[0], "/ready", 200)
```
nhưng hàm được import là `images.get_health(cid, path, expected)` — **chỉ nhận 3 tham số**, không có `service[0]`. Gọi với 4 đối số vị trí sẽ ném `TypeError` ngay khi chạy, nhưng *chỉ* trên nhánh `if image:` của `run()` (tức khi kiểm trên Docker image, không phải khi build thẳng binary) — nên lỗi này không lộ ra trừ khi ai đó chạy `g92.py --image <id>`.

Commit thứ hai (`35758ae`, 04:59:02 UTC, 31 phút sau) sửa đúng dòng đó thành `get_health(cid, "/ready", 200)` — khớp chữ ký hàm thật. Đây là một ví dụ tốt về tự phát hiện và sửa nhanh lỗi thật (không phải lỗi logic nghiệp vụ, chỉ là sai số tham số), nhưng cũng cho thấy: **đường kiểm trên Docker image của ma trận G9.2 nhiều khả năng chưa từng chạy thành công cho tới khi commit sửa này được áp dụng** — bất kỳ số liệu "PASS" nào được ghi lại cho nhánh `--image` trước thời điểm `35758ae` (ví dụ trong báo cáo đầu của `g92.py` nếu có) cần được coi là chưa xác thực. `docs/g9.2/results.md` ở nhánh ghép ghi nhận đúng việc này ("lần đầu đọc xong nhưng dừng vì runner gọi `get_health` thừa đối số... Không tính lượt đó"), nên không có gì bị che giấu — chỉ đáng nêu lại ở đây vì đây chính là nơi lỗi được sinh ra.

## Rủi ro / góp ý

1. Toàn bộ bộ kiểm trong luồng D cần Docker + PostgreSQL thật và không chạy được trong phiên review này (không có môi trường). Đánh giá ở trên dựa trên đọc kỹ logic kịch bản, không phải chạy lại và xác nhận kết quả.
2. `reload.py::interrupt()` tạo tới 999 dòng dữ liệu bổ sung (`generate_series(4,999)`) chỉ để kiểm giới hạn 1000/1001 dòng — hợp lý cho mục đích kiểm biên, không phải vấn đề.

## Kết luận

Luồng D không viết code sản phẩm mới nhưng bộ kiểm bổ sung cho G9.2 bao phủ đúng các điểm rủi ro nhất mà ba luồng kia tạo ra (race lúc nạp lại, race lúc rút phiên, drift schema ngầm, biên giá trị int32) — đây là phần việc "đối chiếu ứng dụng thật" mà tài liệu kiến trúc đã đặt tên cho vai trò D. Phát hiện một lỗi tham số thật trong commit đầu, đã được tự sửa 31 phút sau trong cùng nhánh; không có vấn đề nào còn tồn đọng cần chặn.
