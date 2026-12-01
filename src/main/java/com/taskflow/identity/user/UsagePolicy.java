package com.taskflow.identity.user;

import java.util.function.LongSupplier;

public interface UsagePolicy {

    Provider provider();

    void beforeLock(Long userId);

    void beforeCreate(User user, UsageResource resource, LongSupplier ownedCount);

    void beforeMutation(User user);
}
