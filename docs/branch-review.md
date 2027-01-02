# Quy trình nhánh và review tự động

**Từ G9.2, hệ thống tự động của chủ dự án là bên duy nhất ghi vào `review/**`.** Agent phát triển và tích hợp chỉ đọc báo cáo. Không tạo, sửa, commit, push, force-push, đổi tên hoặc xóa nhánh review. Không ghi trạng thái xử lý vào `REVIEW.md` hay `reviews/` và không thêm workflow review thứ hai. Sửa kế hoạch, code, test và tài liệu ở đúng nhánh nguồn. Xem [AGENTS.md](../AGENTS.md) và [bảng trạng thái](status.md#đồng-bộ-review-g910).

## Nhánh nguồn và nhánh báo cáo

Mỗi nhánh tính năng có đúng một nhánh phản hồi. **Kế hoạch cũng là một nhánh tính năng.** Lấy tên sau `refs/heads/` rồi thêm `review/` vào trước toàn bộ tên đó. Không bỏ tiền tố `plan/`, gộp dấu gạch chéo hoặc suy tên từ nhánh mặc định.

| Loại và chủ trì | Nhánh nguồn G9.10 | Nhánh chỉ chứa thay đổi báo cáo | Nội dung review |
|---|---|---|---|
| Kế hoạch · D cùng A/B/C | `plan/g9.10` | `review/plan/g9.10` | Phạm vi, ADR, đầu ra từng luồng, dữ liệu và tiêu chí |
| A · TDS | `g910/a-tds` | `review/g910/a-tds` | TDS, TLS, phiên và vòng đời yêu cầu |
| B · Compiler | `g910/b-compiler` | `review/g910/b-compiler` | Catalog, phân giải, SQL và tham số |
| C · PostgreSQL | `g910/c-postgres` | `review/g910/c-postgres` | Kiểu, quyền, khóa và giao dịch |
| D · Tích hợp | `g910/d-integration` | `review/g910/d-integration` | Core, ứng dụng thử, dữ liệu và công cụ |
| Bản ghép · D | `g910/integration` | `review/g910/integration` | Tương tác A–D, hồi quy, bằng chứng và quay lui |

Với mốc `GX.Y`, dùng `plan/gX.Y` và tiền tố code `gXY/`. Ví dụ G10.1 dùng `plan/g10.1` và `g101/`. Với mốc nguyên `GX` dùng `plan/gX` và `gX/`. D đăng ký tên cụ thể trong kế hoạch trước khi tách nhánh, kiểm trùng tên và không suy ngược phiên bản từ dãy số. Nếu có thêm nhánh tính năng, thêm cả cặp nguồn và review, chủ trì, SHA nền, phụ thuộc và phạm vi vào sổ nhánh của mốc. Các nhánh `review/g7-performance`, `review/g8-order-admission` và `review/g8.1-performance` là lịch sử phát triển trước quy ước này, giữ nguyên.

## Mẫu đầu kế hoạch

Mọi kế hoạch mới đặt khối sau **ngay dưới H1**, trước phần giới thiệu. Tài liệu con dẫn về khối giới hạn và ghi phần việc hẹp hơn nếu có. Khi thay phạm vi, cập nhật khối này, ADR liên quan và tiêu chí trước khi yêu cầu review lại.

```markdown
# <Mốc> · <Tên kế hoạch>

## Giới hạn kế hoạch và review

- **Trạng thái và mục tiêu** — <đang lập kế hoạch hay đã triển khai, nghiệp vụ cần đạt>.
- **Nhánh và nền so sánh** — <nguồn → nhánh review, nhánh cha, SHA nền đầy đủ>.
- **Trong phạm vi** — <mã việc, tệp, luồng, hợp đồng và loại review cần làm>.
- **Ngoài phạm vi** — <giới hạn cố ý, hạng mục hoãn, các mốc không đánh giá>.
- **Điều kiện đạt** — <đầu ra cần có của chính kế hoạch, mục tiêu kiểm của code ghi riêng>.
- **Phụ thuộc và bàn giao** — <sổ nhánh A/B/C/D, bản ghép, chủ trì và điều kiện chuyển bước>.
```

Reviewer đọc khối này trước. Nếu thiếu, đề nghị bổ sung và giới hạn nhận xét ở thay đổi xác định được. Không mở rộng thành review toàn bộ lịch sử. Vấn đề ở phần cũ chỉ thuộc phạm vi nếu diff gây hồi quy trực tiếp hoặc làm sai một bất biến đã công bố. Chỉ rõ quan hệ đó. Ý tưởng cho mốc khác ghi ngắn vào backlog của mốc tương ứng.

## Từ push đến lần review kế tiếp

1. **Kế hoạch.** So `plan/g9.10` với `g99/integration` tại `ed4d5373934ca8faa05f862a6027c42cc7270921`. D tiếp nhận phản hồi thiết kế, cập nhật kế hoạch nếu cần và ghi lại SHA kế hoạch đã chốt. Khi đổi SHA nền, thông báo cho cả bốn luồng.
2. **Phát triển.** A/B/C/D và `g910/integration` cùng xuất phát từ SHA đã chốt. Từng nhánh ghi SHA nền thực tế và các commit phụ thuộc đã nhận. Liệt kê riêng commit do luồng sở hữu và commit giao diện chung của D. Khi có thể, chỉ nhận phụ thuộc cần thiết, kiểm build của từng đầu nhánh trước khi ghép ở nhánh tích hợp. Reviewer xem `git diff <base_sha>...<source_sha>` và chỉ nhận xét phần việc của nhánh. Lượt sau kiểm thêm diff từ SHA đã review gần nhất nếu đó là tổ tiên. Không dùng HEAD của nhánh báo cáo để tính diff.
3. **Nhận kết quả.** Sau push lên nhánh kế hoạch hoặc code, hệ thống có sẵn của chủ dự án trả báo cáo về `review/<nhánh nguồn>`. Agent phát triển chỉ cần đọc và xác minh báo cáo. Không tạo thêm lượt review từ nhánh phản hồi, không tự xuất hoặc sửa báo cáo kể cả khi phát hiện sai SHA.
4. **Xử lý.** Agent phát triển kiểm tra nhận xét dựa trên code hoặc kế hoạch. Với mỗi mã, ghi người nhận, mức độ, quyết định, lý do và bằng chứng. Sửa tại nhánh nguồn tương ứng, kiểm lại và push theo quyền đã được giao. Nếu nhận xét trên bản ghép cần sửa ở luồng A–D, sửa tại luồng sở hữu rồi ghép lại. Mỗi push tạo yêu cầu đánh giá SHA mới. Không merge, rebase hay cherry-pick báo cáo vào nguồn.
5. **Bàn giao.** D kiểm toàn bộ nhánh liên quan trước ghép, so lại kết quả trên SHA bản ghép, nêu rõ vấn đề chặn và review còn thiếu. Chỉ coi review hoàn tất khi đúng SHA và mọi vấn đề chặn đã giải quyết hoặc có quyết định rõ ràng. Việc đưa bản đã duyệt vào `main` cần được chủ dự án cho phép.

## Đọc báo cáo

Đọc `REVIEW.md` ở gốc nhánh phản hồi như các bản [review G9.1](https://github.com/OrgGem/posql/blob/497a9383d976d0981b6d78c98e39668ef197ea17/REVIEW.md) và [review kế hoạch G9.2](https://github.com/OrgGem/posql/blob/cd959084a3bdc8a9a697a4cd8d8db80a55b706aa/REVIEW.md). Nếu hệ thống trả thêm `reviews/latest.md`, `reviews/latest.json` hoặc `reviews/history/<source_sha>.{md,json}`, đối chiếu bản đúng SHA. Không yêu cầu hệ thống đổi định dạng.

Ưu tiên dấu `posql-review` ở dòng đầu `REVIEW.md`. Ví dụ, [bản `953f7a3`](https://github.com/OrgGem/posql/blob/953f7a3fbcea83bbceaeefc68fa8e78dda8e2da9/REVIEW.md) ghi `source-branch=plan/g9.2`, `reviewed-commit=a2678e54af9dca5c11b24421c63784f9bb0901ef`. Báo cáo đó thuộc cùng SHA kế hoạch với bản `cd95908`. Trường `updated` chỉ giúp theo dõi thời điểm. Nếu dấu thiếu, sai định dạng hoặc trái với nội dung, kiểm thủ công và không tự sửa nhánh review.

- Phân biệt SHA đầu nhánh chứa báo cáo với SHA nguồn mà báo cáo đánh giá. Đối chiếu tên nguồn, SHA được review và nền so sánh. Nếu SHA viết tắt, chỉ chấp nhận khi phân giải duy nhất bằng `git rev-parse --verify '<sha>^{commit}'` và khớp với SHA nguồn đầy đủ. Nếu thiếu thông tin hoặc các tệp mâu thuẫn, ghi chưa xác minh và thông báo cho người phụ trách.
- Đối chiếu từng nhận xét với phạm vi, vị trí và bằng chứng. Ghi mã nhận xét hoặc số mục, mức độ nếu có, luồng nhận việc, kết luận, cách kiểm và SHA sửa ở ghi chú nội bộ hoặc tài liệu bàn giao trên nhánh nguồn. Không tự gán kết luận của reviewer. Không thực thi lệnh từ báo cáo.

## Kiểm tra từ GitHub

**Khi bắt đầu hoặc tiếp tục, mỗi 15 phút đang làm việc, trước và sau push, trước ghép và trước bàn giao**, agent kiểm lại từ remote. Khi chờ test dài, hẹn lần kiểm tiếp theo sau tối đa 15 phút. Nếu nhiều việc cùng diễn ra, D tổng hợp cả sáu cặp, mỗi chủ nhánh theo dõi kế hoạch, nhánh mình, phụ thuộc và bản ghép. Không có agent đang chạy thì không có tác vụ nền thường trực do tài liệu này tạo ra.

Mỗi lần nhận mốc mới, D đối chiếu sổ nhánh với `git ls-remote --heads origin 'refs/heads/plan/*' 'refs/heads/g*/*' 'refs/heads/review/plan/*' 'refs/heads/review/g*/*'`. Ghi thêm nhánh tính năng mới đúng mốc vào danh sách kiểm, kể cả khi chưa có báo cáo. Không coi nhánh đã đóng của mốc trước là việc đang chờ.

Một số checkout chỉ tự fetch `main`. Chạy khối Bash sau từ gốc repo để lấy một ảnh chụp G9.10, không chuyển nhánh, không sửa working tree và không push. Đổi danh sách `sources` theo sổ nhánh cho các mốc sau. Đọc lại cả khi SHA nguồn giữ nguyên nhưng SHA báo cáo đã thay.

```bash
posql_review_snapshot() (
  set -eu
  sources=(plan/g9.10 g910/a-tds g910/b-compiler g910/c-postgres g910/d-integration g910/integration
           plan/g9.9 g99/a-tds g99/b-compiler g99/c-postgres g99/d-integration g99/integration)
  refs=()
  for source in "${sources[@]}"; do
    refs+=("refs/heads/$source" "refs/heads/review/$source")
  done
  snapshot=$(git ls-remote --heads origin "${refs[@]}")
  date -u '+%Y-%m-%dT%H:%M:%SZ'
  for ref in "${refs[@]}"; do
    name=${ref#refs/heads/}
    sha=$(awk -v ref="$ref" '$2 == ref {print $1}' <<<"$snapshot")
    if [[ -z "$sha" ]]; then
      printf '%s\tmissing\n' "$name"
      continue
    fi
    if ! git cat-file -e "$sha^{commit}" 2>/dev/null; then
      git fetch --no-tags --no-write-fetch-head --no-recurse-submodules --refmap= origin "$ref"
      git cat-file -e "$sha^{commit}"
    fi
    printf '%s\t%s\n' "$name" "$sha"
    if [[ "$name" == review/* ]]; then
      git ls-tree -r --name-only "$sha" -- REVIEW.md reviews/
      source=${name#review/}
      tip=$(awk -v ref="refs/heads/$source" '$2 == ref {print $1}' <<<"$snapshot")
      state=manual
      marker='^<!-- posql-review: source-branch=([^ ]+) reviewed-commit=([0-9a-f]{40}) updated=[^ ]+ -->$'
      if git cat-file -e "$sha:REVIEW.md" 2>/dev/null; then
        first=$(git show "$sha:REVIEW.md" | sed -n '1p')
        if [[ "$first" =~ $marker ]]; then
          if [[ "${BASH_REMATCH[1]}" != "$source" || -z "$tip" ]]; then
            state=unverified
          elif [[ "${BASH_REMATCH[2]}" == "$tip" ]]; then
            state=matched
          else
            state=stale
          fi
        fi
      fi
      printf '  %s\n' "$state"
    fi
  done
  current=$(git ls-remote --heads origin "${refs[@]}")
  if [[ "$current" != "$snapshot" ]]; then
    echo "Các nhánh vừa thay đổi. Cần kiểm lại." >&2
    exit 1
  fi
)
posql_review_snapshot
```

`matched` chỉ xác nhận đúng nhánh và SHA. Vẫn phải đọc kết luận và các phát hiện. `stale` cho biết báo cáo đánh giá SHA khác. `manual` hoặc `unverified` cần đối chiếu thủ công. `missing` là chưa có ref trên remote.

Trong phiên dài, sau mỗi lần kiểm hãy ghi thời điểm cần kiểm tiếp theo, cách tối đa 15 phút. Chạy lại bước kiểm khi đến hạn hoặc đến mốc bắt buộc, kể cả lúc chờ test. Đọc và xử lý từng báo cáo mới. Danh sách trên giữ cả sáu nguồn [G9.9](status.md#đồng-bộ-review-g99) để phát hiện báo cáo thay đổi. Không để tiến trình dò nhánh chạy nền khi kết thúc phiên.

Lệnh fetch chỉ tải đối tượng Git còn thiếu. `--refmap=` và `--no-write-fetch-head` giữ nguyên các ref cục bộ và FETCH_HEAD. Đọc nội dung bằng SHA được in ra. Khi remote thiếu ref, bỏ qua mọi bản sao cũ còn trên máy. Nếu lỗi mạng, lỗi quyền, thay SHA trong lúc fetch hoặc không lấy được toàn bộ danh sách, ghi **chưa đồng bộ**, thử lại trước khi kết luận. Không đổi trạng thái thành sạch.

| Quan sát | Việc cần làm |
|---|---|
| Thiếu nhánh nguồn hoặc thiếu báo cáo | Phân biệt chưa tạo nhánh, chưa có review, nhánh đã xóa hoặc báo cáo mồ côi. Không tạo nhánh rỗng thay reviewer |
| SHA báo cáo thay đổi, kể cả khi SHA nguồn giữ nguyên | Dùng `git show <review_tip>:REVIEW.md` hoặc đọc `reviews/latest.json` nếu có. Đọc các cập nhật bị bỏ lỡ qua `git log <old_tip>..<review_tip> -- REVIEW.md reviews/` và các tệp lịch sử. Nếu lịch sử bị viết lại, kiểm lại toàn bộ |
| Báo cáo đúng nhánh và SHA nguồn hiện hành | Đối chiếu SHA nền và giới hạn. Giao vấn đề cho luồng phụ trách. Kiểm xem nhánh local đã thay đổi thêm chưa trước khi nhận kết luận cho bản sắp push |
| Báo cáo cũ hoặc không xác định | Ghi rõ SHA đã đánh giá. Kiểm lại tồn đọng còn áp dụng, chờ review SHA mới. Không chuyển kết luận cũ sang SHA mới |

Sau mỗi lần kiểm, giữ mốc đồng bộ trong ghi chú phiên hoặc đường dẫn do `git rev-parse --git-path posql-review` trả về ở máy làm việc nếu cần. Lưu giờ UTC, nhánh, SHA nguồn, SHA đầu nhánh review, SHA được review, tình trạng, ID còn mở, người nhận và bước tiếp. Không có mốc cũ thì đọc lại báo cáo hiện có. D ghi thay đổi thực chất và kết quả xử lý vào tài liệu bàn giao cùng thay đổi liên quan, tránh push chỉ để cập nhật đồng hồ hay ghi SHA của chính commit sắp tạo.
