package native

import (
	"context"
	"time"

	"go.laravel.com/date"
	"go.laravel.com/model"

	"app/models"
)

// PruneDrafts is the native function `prune_drafts`, declared in highlevel/ as:
//
//	native fn prune_drafts(older_than_days: integer) -> integer
//
// It deletes the draft orders made more than so many days ago, and says how many.
func PruneDrafts(ctx context.Context, olderThanDays int64) (int64, error) {
	before := date.Now(ctx).AddDate(0, 0, -int(olderThanDays)).UTC().Format(time.DateTime)
	return model.Query[models.Order]().WhereEq("status", "draft").WhereLt("created_at", before).Delete(ctx)
}
