//! The GraphQL texts and the search of pull requests.

use nerve_contracts::{
    GithubPrListFilters, GithubPrListFiltersAuthor, GithubPrListFiltersDrafts,
    GithubPrListFiltersSort,
};

pub const CORE_FIELDS: &str = "
  number title url state isDraft headRefName baseRefName headRefOid baseRefOid
  headRepository { nameWithOwner }
  updatedAt createdAt additions deletions changedFiles
  commentCount: comments { totalCount }
  author { login avatarUrl }
";

pub const CONVERSATION_FIELDS: &str = "
  body createdAt updatedAt
  comments(first: 100) {
    nodes { id databaseId body createdAt updatedAt url author { login avatarUrl } }
  }
  reviews(first: 100) {
    nodes { id databaseId state body submittedAt url author { login avatarUrl } }
  }
";

pub const OVERVIEW_FIELDS: &str = "
  headRefOid baseRefOid mergeable mergeStateStatus reviewDecision
  viewerCanMergeAsAdmin
  mergedAt closedAt mergedBy { login } mergeCommit { oid abbreviatedOid }
  labels(first: 100) { nodes { name color } }
  reviewRequests(first: 100) {
    nodes {
      requestedReviewer {
        ... on User { login avatarUrl }
        ... on Team { slug avatarUrl }
      }
    }
  }
";

pub const CHECK_FIELDS: &str = "
  commits(last: 1) {
    nodes {
      commit {
        statusCheckRollup {
          contexts(first: 100) {
            nodes {
              __typename
              ... on CheckRun { name status conclusion detailsUrl startedAt completedAt checkSuite { app { name } } }
              ... on StatusContext { context state targetUrl }
            }
          }
        }
      }
    }
  }
";

pub const REPOSITORY_SETTINGS_FIELDS: &str = "
  mergeCommitAllowed squashMergeAllowed rebaseMergeAllowed
";

pub const COMMITS_FIELDS: &str = "commits(first: 100) {
  nodes { commit { oid messageHeadline authoredDate additions deletions author { user { login } } authors(first: 1) { nodes { name } } } }
}";

pub fn repository_query(fields: &str, include_settings: bool) -> String {
    let settings = if include_settings {
        REPOSITORY_SETTINGS_FIELDS
    } else {
        ""
    };
    format!(
        "query PullRequest($owner: String!, $repo: String!, $number: Int!) {{
    repository(owner: $owner, name: $repo) {{
      {settings}
      pullRequest(number: $number) {{ {fields} }}
    }}
  }}"
    )
}

pub fn pr_list_query() -> String {
    format!(
        "query PullRequests($query: String!) {{
  viewer {{ login }}
  search(query: $query, type: ISSUE, first: 10) {{
    nodes {{
      ... on PullRequest {{
        number title url state isDraft headRefName baseRefName headRefOid headRepository {{ nameWithOwner }} labels(first: 100) {{ nodes {{ name color }} }} reviewRequests(first: 100) {{ nodes {{ requestedReviewer {{ ... on User {{ login }} }} }} }} updatedAt
        additions deletions author {{ login }}
        commentCount: comments {{ totalCount }}
        {CHECK_FIELDS}
      }}
    }}
  }}
}}"
    )
}

pub const PR_FILE_DIFF_QUERY: &str = "
  query PullRequestFileDiff(
    $owner: String!
    $repo: String!
    $number: Int!
    $headOwner: String!
    $headRepo: String!
    $originalExpression: String!
    $modifiedExpression: String!
    $loadOriginal: Boolean!
    $loadModified: Boolean!
  ) {
    repository(owner: $owner, name: $repo) {
      pullRequest(number: $number) {
        baseRefOid
        headRefOid
        headRepository { nameWithOwner }
      }
      original: object(expression: $originalExpression) @include(if: $loadOriginal) {
        ... on Blob { byteSize isBinary isTruncated text }
      }
    }
    headRepository: repository(owner: $headOwner, name: $headRepo)
      @include(if: $loadModified) {
      modified: object(expression: $modifiedExpression) {
        ... on Blob { byteSize isBinary isTruncated text }
      }
    }
  }
";

pub const ISSUE_FIELDS: &str = "
  number title url state stateReason(enableDuplicate: true) createdAt updatedAt
  author { login avatarUrl }
  commentCount: comments { totalCount }
  labels(first: 20) { nodes { name color } }
  assignees(first: 10) { nodes { login avatarUrl } }
  milestone { title }
  closedByPullRequestsReferences(first: 10, includeClosedPrs: true) {
    nodes { number title url state isDraft }
  }
";

pub const ISSUE_TEXT_FIELDS: &str = "
  body
  comments(last: 100) {
    nodes { id databaseId author { login avatarUrl } body createdAt updatedAt url }
  }
";

fn quote(value: &str) -> String {
    format!("\"{}\"", value.replace('\\', "\\\\").replace('"', "\\\""))
}

pub fn pr_search(filters: &GithubPrListFilters) -> String {
    let mut search = vec!["is:pr".to_string(), "is:open".to_string()];
    match filters.author {
        GithubPrListFiltersAuthor::Me => search.push("author:@me".into()),
        GithubPrListFiltersAuthor::Username => {
            if let Some(name) = filters.username.as_deref().filter(|name| !name.is_empty()) {
                search.push(format!("author:{}", quote(name)));
            }
        }
        GithubPrListFiltersAuthor::Any => {}
    }
    if filters.review_requested {
        search.push("review-requested:@me".into());
    }
    if let Some(head) = filters.head.as_deref().filter(|head| !head.is_empty()) {
        search.push(format!("head:{}", quote(head)));
    }
    search.extend(
        filters
            .labels
            .iter()
            .map(|label| format!("label:{}", quote(label))),
    );
    if !filters.title.is_empty() {
        search.push(format!("in:title {}", quote(&filters.title)));
    }
    match filters.drafts {
        GithubPrListFiltersDrafts::Exclude => search.push("draft:false".into()),
        GithubPrListFiltersDrafts::Only => search.push("draft:true".into()),
        GithubPrListFiltersDrafts::Include => {}
    }
    let order = match filters.sort {
        GithubPrListFiltersSort::UpdatedAsc => "asc",
        GithubPrListFiltersSort::UpdatedDesc => "desc",
    };
    search.push(format!("sort:updated-{order}"));
    search.join(" ")
}
