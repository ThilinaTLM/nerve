<script lang="ts">
import type { RunStatusNotice } from "../../state/transcript-types";
import NoticeCard from "./NoticeCard.svelte";
import { runStatusNoticeModel } from "./run-status-notice";

type Props = { notice: RunStatusNotice };

let { notice }: Props = $props();

const model = $derived(runStatusNoticeModel(notice));
</script>

<NoticeCard notice={model} layoutRevision={notice.state} bodyVisible={false} />
