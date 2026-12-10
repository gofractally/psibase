# AI PR reviewer: label eval

A test of how well an LLM assigns real human review comments to the five categories defined in [ai-pr-reviewer.md](ai-pr-reviewer.md):

1. Code style
2. Logic issues
3. Test issues
4. Comment style
5. AI common mistakes

## Status

The eval run is blocked until Michael's laptop is online and the path to his local review-comments database is provided.

## Data source

- Michael's local review-comments database on his laptop. Its comments are already pulled from GitHub and tagged with the five categories above. Those tags are the ground truth.
- Nothing is fetched from GitHub. The eval reads only the local database, from a copy of the file.

## Sample

- About 40 entries.
- Filter, applied before sampling:
  - The comment's author is S. Watanabe or James Mark.
  - The pull request's author is `cool-ant`.
- Only comments that carry a ground-truth tag are eligible.
- Sampling is stratified by ground-truth tag so every category is represented. A category with fewer eligible comments than its share contributes all of them, and the remainder is filled from the other categories in proportion to their size.
- The sample uses a fixed random seed, and the selected comment IDs are saved with the results so the run can be repeated.
- If fewer than about 40 comments pass the filter, all of them are used and the shortfall is reported.

## Model input

Each entry gives the model:

- the review comment text,
- the code the comment is anchored to, with surrounding context,
- the five category names and a one-line definition of each.

The model returns exactly one category per comment. The ground-truth tags are never shown to the model.

## Procedure

1. Copy the database file and open the copy read-only.
2. Apply the filter and draw the sample.
3. Tag each sampled comment with the LLM, at temperature 0 where the model supports it.
4. Compare each predicted tag with the stored ground-truth tag.
5. Compute the metrics below.

## Metrics

- Per category:
  - Precision: of the comments the model put in that category, the share whose ground truth is that category.
  - Recall: of the comments whose ground truth is that category, the share the model put there.
  - Support: the number of ground-truth comments in that category.
- Overall accuracy: correct predictions divided by sampled comments.
- A five-by-five confusion matrix of ground truth against prediction.
- A category with no predictions shows precision as not defined rather than zero.

With about 40 entries, each category has only a handful of examples, so per-category numbers are indicative, not conclusive.

## Results

- Results are posted in the Grok Bot chat with Michael as a table: one row per category with precision, recall and support, then overall accuracy and the confusion matrix.
- The one-line summary names the overall accuracy and the weakest category.
- The raw per-comment results (comment ID, ground truth, prediction) are kept locally with the run and are not committed to this repository.
