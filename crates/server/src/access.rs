//! Who may see and change what (S1, S3–S6).
//!
//! Every access check goes through this module. A category is its owner's, and they can share it
//! with other users, its members: a member of a category is also a member of everything nested in
//! it (S4). A category without members on itself or a category it is in is private. Every
//! category nested in another has the same owner as its parent, so a category tree belongs to
//! one owner, whoever it is shared with.

use std::collections::{HashMap, HashSet};

use cot::auth::db::DatabaseUser;
use cot::db::{Auto, DatabaseBackend, ForeignKey, Model, query};
use eventually_api as api;

use crate::api::error::ApiError;
use crate::models::{Category, Membership, Task};

/// A user's role in a category (S5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    /// Manages the members and the category itself, and works with its tasks.
    Owner,
    /// Works with the tasks.
    Editor,
}

impl Role {
    pub(crate) fn view(self) -> api::Role {
        match self {
            Self::Owner => api::Role::Owner,
            Self::Editor => api::Role::Editor,
        }
    }
}

/// The category trees of some owners and who they are shared with.
#[derive(Debug, Default)]
pub(crate) struct Sharing {
    categories: HashMap<i64, Category>,
    /// The members added to each category.
    members: HashMap<i64, Vec<Membership>>,
}

impl Sharing {
    /// The categories `user_id` owns or is a member of, with the rest of their owners' trees.
    pub(crate) async fn of_user<DB: DatabaseBackend>(
        mut db: DB,
        user_id: i64,
    ) -> cot::Result<Self> {
        let user = ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(user_id));
        let mut owners = HashSet::from([user_id]);
        for membership in query!(Membership, $user == user).all(&mut db).await? {
            let category_id = foreign_key_id(&membership.category);
            if let Some(category) = query!(Category, $id == category_id).get(&mut db).await? {
                owners.insert(foreign_key_id(&category.owner));
            }
        }
        Self::of_owners(&mut db, owners).await
    }

    /// The category tree `category` is in, with who it is shared with.
    pub(crate) async fn around<DB: DatabaseBackend>(
        db: DB,
        category: &Category,
    ) -> cot::Result<Self> {
        Self::of_owners(db, [foreign_key_id(&category.owner)]).await
    }

    async fn of_owners<DB: DatabaseBackend>(
        mut db: DB,
        owners: impl IntoIterator<Item = i64>,
    ) -> cot::Result<Self> {
        let mut sharing = Self::default();
        for owner_id in owners {
            let owner = ForeignKey::<DatabaseUser>::PrimaryKey(Auto::fixed(owner_id));
            for category in query!(Category, $owner == owner).all(&mut db).await? {
                sharing.categories.insert(id_of(&category), category);
            }
        }
        // a server has few members, far fewer than tasks
        for membership in Membership::objects().all(&mut db).await? {
            let category_id = foreign_key_id(&membership.category);
            if sharing.categories.contains_key(&category_id) {
                sharing
                    .members
                    .entry(category_id)
                    .or_default()
                    .push(membership);
            }
        }
        for members in sharing.members.values_mut() {
            members.sort_by_key(|membership| (membership.joined, membership.id));
        }
        Ok(sharing)
    }

    /// The category with this ID, if it is in these trees.
    pub(crate) fn category(&self, id: i64) -> Option<&Category> {
        self.categories.get(&id)
    }

    /// The category and the categories it is in, nearest first.
    fn lineage(&self, id: i64) -> Vec<i64> {
        let mut ids = vec![id];
        while let Some(parent) = self
            .categories
            .get(ids.last().expect("never empty"))
            .and_then(|category| category.parent.as_ref())
        {
            ids.push(foreign_key_id(parent));
        }
        ids
    }

    /// The members of the category: those added to it and to the categories it is in (S4), each
    /// once, the longest-standing first.
    pub(crate) fn members(&self, id: i64) -> Vec<&Membership> {
        let mut seen = HashSet::new();
        let mut members: Vec<&Membership> = self
            .lineage(id)
            .into_iter()
            .flat_map(|id| self.members.get(&id).into_iter().flatten())
            .filter(|membership| seen.insert(foreign_key_id(&membership.user)))
            .collect();
        members.sort_by_key(|membership| (membership.joined, membership.id));
        members
    }

    /// The members added to the category itself.
    pub(crate) fn own_members(&self, id: i64) -> &[Membership] {
        self.members.get(&id).map_or(&[], Vec::as_slice)
    }

    /// Whether the category is shared, on its own or through a category it is in (S4).
    pub(crate) fn is_shared(&self, id: i64) -> bool {
        self.lineage(id)
            .into_iter()
            .any(|id| !self.own_members(id).is_empty())
    }

    /// The owner of the category.
    pub(crate) fn owner(&self, id: i64) -> Option<i64> {
        self.categories
            .get(&id)
            .map(|category| foreign_key_id(&category.owner))
    }

    /// The role of `user_id` in the category, if they can see it.
    pub(crate) fn role(&self, user_id: i64, id: i64) -> Option<Role> {
        if self.owner(id)? == user_id {
            return Some(Role::Owner);
        }
        self.members(id)
            .iter()
            .any(|membership| foreign_key_id(&membership.user) == user_id)
            .then_some(Role::Editor)
    }

    /// Whether `user_id` can be assigned the category's tasks: they are its owner or a member
    /// (S6).
    pub(crate) fn can_be_assigned(&self, user_id: i64, id: i64) -> bool {
        self.role(user_id, id).is_some()
    }

    /// The IDs of the category and everything nested in it, parents before their children.
    pub(crate) fn subtree(&self, id: i64) -> Vec<i64> {
        let mut ids = vec![id];
        let mut next = 0;
        while let Some(&parent_id) = ids.get(next) {
            let mut children: Vec<i64> = self
                .categories
                .values()
                .filter(|category| category.parent.as_ref().map(foreign_key_id) == Some(parent_id))
                .map(id_of)
                .collect();
            children.sort_unstable();
            ids.extend(children);
            next += 1;
        }
        ids
    }

    /// The categories `user_id` can see, as they see them: a category whose parent they can't
    /// see is top-level for them (S4). These copies are for reading only, never for storing.
    pub(crate) fn visible(&self, user_id: i64) -> Vec<Category> {
        let mut visible: Vec<Category> = self
            .categories
            .values()
            .filter(|category| self.role(user_id, id_of(category)).is_some())
            .cloned()
            .collect();
        let ids: HashSet<i64> = visible.iter().map(id_of).collect();
        for category in &mut visible {
            if category
                .parent
                .as_ref()
                .is_some_and(|parent| !ids.contains(&foreign_key_id(parent)))
            {
                category.parent = None;
            }
        }
        visible.sort_by_key(|category| (!category.is_inbox, id_of(category)));
        visible
    }

    /// The API representation of the category as `user_id`, who can see it, sees it.
    pub(crate) fn view(&self, user_id: i64, category: &Category) -> api::Category {
        let id = id_of(category);
        let parent_id = category
            .parent
            .as_ref()
            .map(foreign_key_id)
            .filter(|&parent| self.role(user_id, parent).is_some());
        api::Category {
            id,
            name: category.name.clone(),
            parent_id,
            is_inbox: category.is_inbox,
            owner_id: foreign_key_id(&category.owner),
            shared: self.is_shared(id),
            role: self.role(user_id, id).unwrap_or(Role::Owner).view(),
        }
    }
}

/// Returns the category if `user_id` may see it, with their role in it. Categories the user can't
/// see are reported as missing, so their IDs don't reveal that they exist.
pub(crate) async fn category_with_role<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    category_id: i64,
) -> cot::Result<(Category, Role)> {
    let not_found = || ApiError::NotFound("category");
    let category = query!(Category, $id == category_id)
        .get(&mut db)
        .await?
        .ok_or_else(not_found)?;
    let sharing = Sharing::around(&mut db, &category).await?;
    let role = sharing.role(user_id, category_id).ok_or_else(not_found)?;
    Ok((category, role))
}

/// Returns the category if `user_id` may see it and work with its tasks: as its owner or as an
/// editor (S5).
pub(crate) async fn category<DB: DatabaseBackend>(
    db: DB,
    user_id: i64,
    category_id: i64,
) -> cot::Result<Category> {
    Ok(category_with_role(db, user_id, category_id).await?.0)
}

/// Returns the category if `user_id` owns it: only the owner manages the category itself and
/// its members (S5).
pub(crate) async fn owned_category<DB: DatabaseBackend>(
    db: DB,
    user_id: i64,
    category_id: i64,
) -> cot::Result<Category> {
    match category_with_role(db, user_id, category_id).await? {
        (category, Role::Owner) => Ok(category),
        (_, Role::Editor) => Err(ApiError::OwnerOnly.into()),
    }
}

/// Returns the task and its category if `user_id` may access them.
pub(crate) async fn task<DB: DatabaseBackend>(
    mut db: DB,
    user_id: i64,
    task_id: i64,
) -> cot::Result<(Task, Category)> {
    let Some(task) = query!(Task, $id == task_id).get(&mut db).await? else {
        return Err(ApiError::NotFound("task").into());
    };
    let category_id = foreign_key_id(&task.category);
    let category = category(&mut db, user_id, category_id)
        .await
        .map_err(|_| ApiError::NotFound("task"))?;
    Ok((task, category))
}

/// The ID a foreign key points to.
pub(crate) fn foreign_key_id<T: Model<PrimaryKey = Auto<i64>>>(key: &ForeignKey<T>) -> i64 {
    key.primary_key()
        .expect("a stored foreign key always has an ID")
}

fn id_of(category: &Category) -> i64 {
    category.id.expect("stored categories have an ID")
}
